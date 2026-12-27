//! 输入框上面那一排：从右边引用的话、拖进来的文件。发出去时一起带上。
use crate::{chat::Page, net::{self, Up}, theme::theme, ui::{self, Icon, icon}};
use futures::StreamExt;
use gpui::{prelude::*, *};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Quote { pub text: String, pub from: String }
/// 刚选好、还没决定要不要问的那段
pub struct Pick { pub quote: Quote, raw: String, pub at: Point<Pixels> }
pub struct Attach { id: String, name: String, file: PathBuf, size: u64, at: u64, done: Option<String>, bad: Option<String>, job: Option<Task<()>> }
#[derive(Default)]
pub struct Tray { pub quotes: Vec<Quote>, pub files: Vec<Attach>, pub pick: Option<Pick>, pub pill: Bounds<Pixels> }
const MOST_FILES: usize = 10;
const MOST_QUOTES: usize = 5;
const LONG: usize = 2500;
/// mini 一次最多收这么多字
const LIMIT: usize = 8000;

impl Tray {
    pub fn any(&self) -> bool { !self.quotes.is_empty() || !self.files.is_empty() }
    /// 现在不能发的原因
    pub fn wait(&self) -> Option<&'static str> { if self.files.iter().any(|f| f.bad.is_some()) { Some("有文件没传上去，重试或者去掉它再发") } else if self.files.iter().any(|f| f.done.is_none()) { Some("文件还在传，传完再发") } else { None } }
}
pub fn compose(quotes: &[Quote], say: &str) -> String {
    if quotes.is_empty() { return say.trim().into(); }
    let l: String = quotes.iter().map(|q| format!("关于{}里的这段：\n“{}”\n\n", q.from, q.text)).collect();
    l + if say.trim().is_empty() { if quotes.len() > 1 { "讲讲这几段" } else { "讲讲这段" } } else { say.trim() }
}
pub fn size_text(n: u64) -> String { if n < 1024 { format!("{n} B") } else if n < 1 << 20 { format!("{} KB", n / 1024) } else { format!("{:.1} MB", n as f64 / 1048576.) } }
/// 太长就在末尾加省略号；n 大约是几个汉字宽
fn short(s: &str, n: f32) -> String {
    if crate::md::wide(s) <= n { return s.into(); }
    let mut o = String::new();
    for c in s.chars() { if crate::md::wide(&o) + 1.5 > n { break; } o.push(c) }
    o + "…"
}
/// 能不能传；不能就说为什么
fn check(p: &Path) -> Result<(String, u64), String> {
    let name = p.file_name().map_or("文件".into(), |n| n.to_string_lossy().into_owned());
    let m = std::fs::metadata(p).map_err(|_| format!("读不到“{name}”"))?;
    if m.is_dir() { return Err(format!("“{name}”是文件夹，压缩成一个文件再拖进来")); }
    if !m.is_file() { return Err(format!("“{name}”传不了")); }
    if m.len() == 0 { return Err(format!("“{name}”是空文件")); }
    if m.len() > net::LARGEST { return Err(format!("“{name}”超过 100 MB，传不了")); }
    Ok((name, m.len()))
}

impl Page {
    fn tell(&self, t: impl Into<String>, cx: &mut Context<Self>) { let t = t.into(); self.store.update(cx, |s, cx| s.tell(t, cx)) }
    /// 选好一段就在旁边问要不要问她
    pub fn picked(&mut self, text: &str, from: String, at: Point<Pixels>, cx: &mut Context<Self>) {
        let raw=text.to_owned();
        if text.trim().is_empty() { return; }
        let short: String = text.chars().take(LONG).collect();
        let text = if short.len() < text.len() { short + "……" } else { short };
        self.tray.pick = Some(Pick { raw, quote: Quote { text, from }, at }); cx.notify()
    }
    pub fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(k) = self.tray.pick.take() else { return };
        if self.tray.quotes.contains(&k.quote) {} else if self.tray.quotes.len() >= MOST_QUOTES { self.tell(format!("一次最多引用 {MOST_QUOTES} 段"), cx) } else { self.tray.quotes.push(k.quote) }
        self.front(window, cx)
    }
    /// 工作区盖住聊天时先让开，再把光标放回输入框
    fn front(&mut self, window: &mut Window, cx: &mut Context<Self>) { self.leave_reading(); self.today=false; if self.work.cover || self.work.open() && f32::from(window.viewport_size().width)<780. { self.work.hidden = true } window.focus(&self.input.focus_handle(cx), cx); cx.notify() }

    pub fn drop_files(&mut self, l: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let mut why: Vec<String> = vec![];
        for p in l {
            if self.tray.files.iter().any(|f| f.file == *p) { continue; }
            if self.tray.files.len() >= MOST_FILES { why.push(format!("一次最多带 {MOST_FILES} 个文件")); break; }
            match check(p) {
                Ok((name, size)) => { let id = net::uuid(); self.tray.files.push(Attach { id: id.clone(), name, file: p.clone(), size, at: 0, done: None, bad: None, job: None }); self.push(&id, cx) }
                Err(e) => why.push(e),
            }
        }
        if !why.is_empty() { let more = why.len().saturating_sub(3); why.truncate(3); self.tell(why.join("；") + &if more > 0 { format!("；还有 {more} 个也传不了") } else { String::new() }, cx) }
        self.front(window, cx)
    }
    fn push(&mut self, id: &str, cx: &mut Context<Self>) {
        let to = self.store.read(cx).to.clone();
        let Some(f) = self.tray.files.iter_mut().find(|f| f.id == id) else { return };
        f.bad = None;
        let (id, mut got) = (f.id.clone(), net::upload(to, f.id.clone(), f.file.clone(), f.name.clone(), 1 << 20));
        f.job = Some(cx.spawn(async move |me, cx| while let Some(u) = got.next().await {
            if me.update(cx, |p: &mut Page, cx| if let Some(f) = p.tray.files.iter_mut().find(|f| f.id == id) {
                match u { Up::At(n, all) => { f.at = n; f.size = all } Up::Done(n, p) => { f.name = n; f.done = Some(p) } Up::Bad(e) => f.bad = Some(e) }
                cx.notify()
            }).is_err() { return; }
        }));
        cx.notify()
    }
    /// 撤回的那句带着文件，放回来还能用，不用再传
    pub fn give_back(&mut self, l: &[(String, String)]) { for (n, p) in l { self.tray.files.push(Attach { id: net::uuid(), name: n.clone(), file: PathBuf::new(), size: 0, at: 0, done: Some(p.clone()), bad: None, job: None }) } }
    /// 把引用、文件和写的话合成一句；发不了就说为什么
    pub fn pack(&mut self, say: &str) -> Result<(String, Vec<(String, String)>), &'static str> {
        if let Some(w) = self.tray.wait() { return Err(w); }
        let text = compose(&self.tray.quotes, say);
        if text.chars().count() > LIMIT { return Err("加上引用太长了，去掉一段再发"); }
        self.tray.quotes.clear();
        Ok((text, self.tray.files.drain(..).filter_map(|f| Some((f.name, f.done?))).collect()))
    }

    pub fn tray(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.tray.any() { return None; }
        let t = theme(cx);
        let chip = |id: ElementId, k: Icon, name: String, what: Hsla, sub: String| div().id(id).flex_none().max_w(px(270.)).h(px(46.)).pl(px(12.)).pr(px(6.)).rounded(px(14.)).bg(t.card).border_1().border_color(t.line).flex().items_center().gap(px(9.)).child(icon(k, 17., t.accent))
            .child(div().min_w_0().flex_1().flex().flex_col().child(div().truncate().text_size(px(13.5)).line_height(px(18.)).child(short(&name, 13.))).child(div().truncate().text_size(px(11.5)).line_height(px(16.)).text_color(what).child(short(&sub, 15.5))));
        let off = |name: &str| div().id("x").role(Role::Button).aria_label(format!("去掉{name}")).flex_none().size(px(24.)).rounded(px(7.)).flex().items_center().justify_center().cursor_pointer().hover(move |s| s.bg(t.tint())).child(icon(Icon::Close, 11., t.soft));
        let quotes: Vec<_> = self.tray.quotes.iter().enumerate().map(|(i, q)| chip(("q", i).into(), Icon::Quote, q.text.replace('\n', " ").trim_start_matches(|c: char| !c.is_alphanumeric()).to_string(), t.soft, q.from.rsplit('/').next().unwrap_or("").trim().to_string()).child(off("这段引用").on_click(cx.listener(move |p, _, _, cx| { if i < p.tray.quotes.len() { p.tray.quotes.remove(i); } cx.notify() })))).collect();
        let files: Vec<_> = self.tray.files.iter().enumerate().map(|(i, f)| {
            let (c, s) = match (&f.bad, &f.done) { (Some(e), _) => (t.red, e.clone()), (_, Some(_)) => (t.soft, if f.size > 0 { size_text(f.size) } else { "已传好".into() }), _ => (t.soft, format!("正在传 {}%", f.at * 100 / f.size.max(1))) };
            let (a, b) = (f.id.clone(), f.id.clone());
            chip(("f", i).into(), Icon::Page, f.name.clone(), c, s).tooltip(ui::tip(f.name.clone()))
                .when(!f.file.as_os_str().is_empty(),|d|{
                    let path=f.file.clone();
                    d.child(ui::word("preview-file","预览",t.accent).text_size(px(12.)).on_click(cx.listener(move|_,_,_,cx|{
                        match std::process::Command::new("/usr/bin/qlmanage").arg("-p").arg(&path)
                            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn(){
                            Ok(mut preview)=>{std::thread::spawn(move||{let _=preview.wait();});}
                            Err(_)=>cx.reveal_path(&path)
                        }
                    })))
                })
                .when(f.bad.is_some(), |d| d.child(ui::word("again", "重试", t.accent).on_click(cx.listener(move |p, _, _, cx| p.push(&a, cx)))))
                .child(off(&f.name).on_click(cx.listener(move |p, _, _, cx| { p.tray.files.retain(|f| f.id != b); cx.notify() })))
        }).collect();
        Some(div().w_full().mb(px(8.)).flex().flex_wrap().gap(px(8.)).children(quotes).children(files))
    }
    /// 选字旁边的小按钮；left 是工作区从哪里开始
    pub fn pill(&mut self, left: f32, all: Size<Pixels>, cx: &mut Context<Self>) -> Option<AnyElement> {
        let k = self.tray.pick.as_ref()?;
        let t = theme(cx);
        let (w, h) = (276., 38.);
        let x = (f32::from(k.at.x) - w / 2.).clamp(left + 8., (f32::from(all.width) - w - 10.).max(left + 8.));
        let y = f32::from(k.at.y) + 14.; let y = if y + h + 10. > f32::from(all.height) { f32::from(k.at.y) - h - 14. } else { y };
        self.tray.pill = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        let dy=if y>f32::from(k.at.y){-6.}else{6.};
        let pill=div().id("selection-actions").absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h))
            .occlude().rounded_full().bg(t.sheet).border_1().border_color(t.line).shadow_md()
            .flex().items_center().justify_center().gap(px(3.))
            .child(ui::word("ask-here","追问",t.accent).on_click(cx.listener(|p,_,w,cx|p.open_aside(w,cx))))
            .child(ui::word("quote-here","引用",t.text).on_click(cx.listener(|p,_,w,cx|p.ask(w,cx))))
            .child(ui::word("copy-here","复制",t.text).on_click(cx.listener(|p,_,_,cx|{
                if let Some(k)=p.tray.pick.take() {
                    cx.write_to_clipboard(ClipboardItem::new_string(k.raw));
                    p.store.update(cx,|s,cx|s.tell("已复制选区",cx));cx.notify()
                }
            })))
            .child(ui::word("rephrase-here","换个说法",t.accent).on_click(cx.listener(|p,_,w,cx|p.rephrase(w,cx))));
        Some(if !self.motion(cx){pill.into_any_element()}else{
            pill.with_animation("selection-in",Animation::new(std::time::Duration::from_millis(140)),
                move |d,f|{let a=(1.-f).powi(3);d.opacity(1.-a).top(px(y+dy*a))}).into_any_element()
        })
    }
    /// 文件拖到窗口上时盖一层；放在哪里都算
    pub fn drop_zone(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !cx.has_active_drag() { return None; }
        let t = theme(cx);
        Some(div().id("drop").absolute().inset_0().occlude().bg(t.back.opacity(0.86)).p(px(18.)).on_drop(cx.listener(|p, l: &ExternalPaths, window, cx| p.drop_files(l.paths(), window, cx)))
            .child(div().size_full().rounded(px(22.)).border_2().border_dashed().border_color(t.accent).flex().flex_col().gap(px(8.)).items_center().justify_center().child(icon(Icon::Page, 34., t.accent)).child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("放开就交给她")).child(div().text_size(px(13.5)).text_color(t.soft).child("一次最多 10 个，每个不超过 100 MB"))).into_any_element())
    }
}
/// 没发出去的那句撤回来：字回输入框，文件回上面那一排
pub fn back(p: &mut Page, text: &str, files: &[(String, String)], cx: &mut Context<Page>) {
    p.give_back(files);
    let text = if !files.is_empty() && text == "看看这些文件" { "" } else { text };
    p.input.update(cx, |i, cx| if i.e.text.trim().is_empty() { i.set(text, cx) } else if !text.is_empty() { let n = format!("{text}\n{}", i.e.text); i.set(&n, cx) });
    cx.notify()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[core::prelude::v1::test]
    fn puts_together() {
        let q = |t: &str| Quote { text: t.into(), from: "论文 a.pdf 第 2 页".into() };
        assert_eq!(compose(&[], " 你好 "), "你好");
        assert_eq!(compose(&[q("权重")], "什么意思？"), "关于论文 a.pdf 第 2 页里的这段：\n“权重”\n\n什么意思？");
        assert!(compose(&[q("甲"), q("乙")], "").ends_with("“乙”\n\n讲讲这几段"));
    }
    #[core::prelude::v1::test]
    fn refuses_folders() {
        let d = std::env::temp_dir().join(format!("kimi-tray-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
        let f = d.join("空.txt"); std::fs::write(&f, "").unwrap();
        assert!(check(&d).unwrap_err().contains("文件夹")); assert!(check(&f).unwrap_err().contains("空文件")); assert!(check(&d.join("没有")).is_err());
        std::fs::write(&f, "a").unwrap(); assert_eq!(check(&f), Ok(("空.txt".into(), 1)));
        std::fs::remove_dir_all(d).ok();
    }
}
