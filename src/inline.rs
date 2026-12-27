//! 只在可见消息里挂载 WebKit。GPUI 的 NativeView 负责裁剪、焦点和遮挡。
use crate::store::Did;
use crate::md::Block;
use crate::theme::theme;
use futures::{StreamExt, channel::mpsc::{self, UnboundedSender}};
use gpui::{prelude::*, *};
use serde_json::{Value, json};
use std::{cell::RefCell, ffi::{c_char, c_void, CStr, CString}, ptr::NonNull, rc::Rc};

unsafe extern "C" {
    fn kimi_inline_new(request: *const c_char, context: *mut c_void,
        emit: extern "C" fn(*mut c_void, *const c_char), dispose: extern "C" fn(*mut c_void)) -> *mut c_void;
    fn kimi_inline_review(view: *mut c_void, value: *const c_char);
    fn kimi_inline_release(view: *mut c_void);
}

// 跨过 WebKit 的回调边界后再更新 GPUI，原生回调中不重入窗口。
extern "C" fn emit(ptr: *mut c_void, message: *const c_char) {
    // SAFETY: Inline.m 在 dispose 之前同步传递仍然存活的 sender 和 UTF8String。
    let tx = unsafe { &*ptr.cast::<UnboundedSender<String>>() };
    let data = unsafe { CStr::from_ptr(message) };
    if let Ok(s) = data.to_str() { let _ = tx.unbounded_send(s.to_owned()); }
}
extern "C" fn dispose(ptr: *mut c_void) {
    // SAFETY: 由 new 交给 KimiInline 的 Box 在 dealloc 中只归还一次。
    drop(unsafe { Box::from_raw(ptr.cast::<UnboundedSender<String>>()) });
}

struct Web(NonNull<c_void>);
impl Drop for Web {
    fn drop(&mut self) {
        // SAFETY: 释放 new 返回的 +1 引用。GPUI 仍持有它自己附加的视图。
        unsafe { kimi_inline_release(self.0.as_ptr()); }
    }
}

#[derive(Default)]
pub struct Progress { height: Option<f32>, step: String }
struct Slot {
    view: Option<NativeView>,
    web: Option<Web>,
    // Compare the borrowed values before serializing the entire review deck.
    review: RefCell<(bool, bool, String)>,
}

impl Slot {
    fn new(owner: crate::Agent, kind: String, body: String, memory: Rc<RefCell<Progress>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = owner.store(cx);
        let s = state.read(cx);
        let key = s.to.key.clone();
        let conv = s.conv.clone();
        let review = s.kept("study:review").unwrap_or("[]").to_owned();
        let (dark, reduce) = (theme(cx).dark, s.reduced() || cx.reduce_motion() || crate::windows::reduced());
        let request = json!({"claude":owner.claude(),"theme":if dark {"dark"} else {"light"},"reduce":reduce,"kind":kind,"body":body,"inline":true,"aside":true,"habit":s.kept("study:habit").unwrap_or("{}"),"review":review,"progress":memory.borrow().step});
        let c = CString::new(request.to_string()).expect("JSON escapes null characters");
        let (tx, mut rx) = mpsc::unbounded::<String>();
        let context = Box::into_raw(Box::new(tx)).cast();
        // SAFETY: GPUI 在主线程渲染，平台端立即复制 JSON 并接管 sender。
        let web = NonNull::new(unsafe { kimi_inline_new(c.as_ptr(), context, emit, dispose) }).map(Web);
        // SAFETY: 由 Web 保活的 WKWebView 尚未加入其他窗口。
        let view = web.as_ref().and_then(|w| unsafe { NativeView::new(w.0, window, cx) }.ok());
        if let Some(v) = &view { v.set_background(theme(cx).card, cx); }
        cx.spawn(async move |me, cx| {
            while let Some(message) = rx.next().await {
                let Ok(data) = serde_json::from_str::<Value>(&message) else { continue };
                let text = data["text"].as_str().unwrap_or("");
                let event = data["kind"].as_str().unwrap_or("");
                if me.update(cx, |slot,cx| {
                    if state.read(cx).to.key != key || key.is_empty() { return }
                    match event {
                        "sound" if state.read(cx).conv == conv && owner.visible(cx) => crate::sound::play(text),
                        "height" => if let Ok(n) = text.parse::<u32>() {
                            let h = n.clamp(56,1900) as f32;
                            if memory.borrow().height != Some(h) {
                                memory.borrow_mut().height = Some(h);
                                cx.notify();
                            }
                        },
                        "scroll" => if let Ok(delta) = text.parse::<f32>() {
                            if delta.is_finite() {
                                state.update(cx, |_, cx| cx.emit(Did::StudyScroll(delta.clamp(-800.,800.))));
                            }
                        },
                        "progress" if text.len() <= 54000 => memory.borrow_mut().step = text.to_string(),
                        "expand" => crate::study::open_at(owner, &kind, &body, &memory.borrow().step, cx),
                        "habit" if text.len() <= 120 => state.update(cx, |s,cx| s.keep("study:habit",Some(text.into()),cx)),
                        "save" if text.len() <= 36000 => state.update(cx, |s,cx| s.keep("study:review",Some(text.into()),cx)),
                        "aside" if matches!(kind.as_str(), "矩阵" | "公式") && !text.trim().is_empty() && text.chars().count() <= 2500 => state.update(cx, |s,cx| {
                            if s.conv == conv { cx.emit(Did::StudyAside(text.to_owned())); }
                            else { s.tell("会话已切换，请回到原会话再追问", cx) }
                        }),
                        "draft" if !text.is_empty() && text.chars().count() <= 6000 => state.update(cx, |s,cx| {
                            if s.conv == conv { cx.emit(Did::Type(text.to_owned())); }
                            else { s.tell("当前会话已切换，学习问题没有填入", cx) }
                        }),
                        "error" => { slot.view=None; slot.web=None; cx.notify(); }
                        _ => {}
                    }
                }).is_err() { break }
            }
        }).detach();
        Self { view, web, review: RefCell::new((dark,reduce,review)) }
    }
}

pub fn render<T:'static>(owner: crate::Agent, b: &Block, memory: Rc<RefCell<Progress>>, window: &mut Window, cx: &mut Context<T>) -> AnyElement {
    let id = SharedString::from(format!("lesson-{}",cx.entity_id().as_u64()));
    let slot = window.use_keyed_state(id, cx, |window, cx| {
        Slot::new(owner, b.text.clone(), b.rows[0][0].clone(), memory.clone(), window, cx)
    });
    let slot = slot.read(cx);
    if let Some(view) = &slot.view {
        let current = owner.store(cx);
        let s = current.read(cx);
        let (dark,reduce) = (theme(cx).dark,s.reduced() || cx.reduce_motion() || crate::windows::reduced());
        let review = s.kept("study:review").unwrap_or("[]");
        let mut last = slot.review.borrow_mut();
        if last.0 != dark || last.1 != reduce || last.2 != review {
            let payload = json!({"claude":owner.claude(),"theme":if dark {"dark"} else {"light"},
                "reduce":reduce,"review":review}).to_string();
            if let (Some(web),Ok(value)) = (&slot.web,CString::new(payload)) {
                // SAFETY: web 由可见槽持有，调用时立刻复制字符串。
                unsafe { kimi_inline_review(web.0.as_ptr(),value.as_ptr()) }
                *last = (dark,reduce,review.to_owned());
            }
        }
        let height = memory.borrow().height.unwrap_or(match b.text.as_str() {
            "代码" => 425., "实验" => 540., "矩阵" => 490., "公式" => 115., _ => 210.,
        });
        return div().w_full().h(px(height)).flex_none().child(view.clone()).into_any_element()
    }
    let (kind,raw)=(b.text.clone(),b.rows[0][0].clone());
    div().flex().flex_col().gap(px(6.)).child(raw.clone())
        .child(crate::ui::button("retry-study","在学习室查看",true,true,cx)
        .on_click(cx.listener(move |_,_,_,cx| crate::study::open(owner, &kind,&raw,cx)))).into_any_element()
}

/// 文档仍用原样式。回答中的显式卡片优先，普通公式和代码在剩余位置自动增强。
pub fn enhance(blocks: &mut [Block]) {
    let mut room = 4usize.saturating_sub(blocks.iter().filter(|b| b.kind=="学习").count());
    let mut explicit = 0;
    for b in blocks {
        if b.kind=="学习" {
            explicit += 1;
            if explicit>4 { b.kind="code"; b.text=b.rows[0][0].clone(); }
            continue
        }
        if room==0 || b.text.trim().is_empty() { continue }
        let mut body=b.text.clone();
        let mode = if b.kind=="math" && body.encode_utf16().count() <= 1800 { "公式" }
        else if b.kind=="code" && body.encode_utf16().count() <= 6000 && body.lines().count() <= 160 {
            match b.mark.as_str() {
                "python"|"python3"|"py" => "代码",
                "js"|"javascript"|"ts"|"typescript"|"jsx"|"tsx"|"c"|"cpp"|"c++"|"csharp"|"cs"|"java"|"kotlin"|"kt"|"swift"|"go"|"rust"|"rs"|"ruby"|"php"|"scala"|"sql"|"r"|"matlab"|"dart"|"lua" => {
                    body=format!("{}\n{}",b.mark,body);
                    "读码"
                }
                _ => continue,
            }
        } else { continue };
        room-=1;
        b.kind="学习"; b.text=mode.into(); b.rows=vec![vec![body]];
    }
}

#[cfg(test)]
mod tests {
    use super::enhance;
    #[test]
    fn enhances_lesson_parts() {
        let mut items = crate::md::blocks("第一段\n~~~py\nx = 3\nprint(x)\n~~~\n第二段\n~~~cpp\nint x = 1;\n~~~\n$$x+1$$\n结尾");
        enhance(&mut items);
        assert_eq!(items.iter().map(|x| x.kind).collect::<Vec<_>>(), ["p","学习","p","学习","学习","p"]);
        assert_eq!(items[1].text,"代码");
        assert_eq!(items[3].rows[0][0],"cpp\nint x = 1;");
        assert_eq!(items[4].text,"公式");
        let mut many = crate::md::blocks(&("~~~py\nprint(1)\n~~~\n".repeat(5) + "~~~学习 实验\n积分\n~~~"));
        enhance(&mut many);
        assert_eq!(many.iter().filter(|b| b.kind=="学习").count(),4);
        assert_eq!(many.last().unwrap().text,"实验");
    }
}
