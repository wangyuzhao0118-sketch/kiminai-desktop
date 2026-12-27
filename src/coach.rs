//! 复核在独立进程里跑。切换会话或关闭面板时让所有旧的响应失效。
use crate::{chat::Page, theme::theme, ui};
use gpui::{prelude::*, *};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Default)]
pub struct Coach {
    revision: usize,
    page: Option<Value>,
    msg: i64,
    origin: Option<(String,String)>,
    learn: bool,
}

impl Coach {
    pub fn clear(&mut self) { self.revision += 1; self.page = None; }
}
impl Page {
    pub fn close_coach(&mut self) { self.coach.clear(); }
    pub fn open_coach(&mut self, op: &str, msg: i64, cx: &mut Context<Self>) {
        self.jobs_open = false;
        self.settings = false;
        self.coach.origin = None;
        self.coach.msg = msg;
        self.coach.learn = op == "learn";
        self.request_coach(json!({"op":op}), cx);
    }
    pub fn resume_activity(&mut self, action: &Value, cx:&mut Context<Self>) {
        self.jobs_open=false;
        self.coach.msg=action["msg"].as_i64().unwrap_or(-1);
        self.coach.origin=Some((crate::store::s(&action["who"]),crate::store::s(&action["conv"])));
        self.request_coach(json!({"op":"status","key":action["key"]}),cx)
    }
    pub fn practice(&mut self, topic: &str, cx:&mut Context<Self>) {
        self.jobs_open=false;
        self.coach.origin=None;
        self.coach.msg=-1;
        self.request_coach(json!({"op":"practice","key":topic}),cx)
    }
    fn request_coach(&mut self, mut action: Value, cx: &mut Context<Self>) {
        self.coach.revision += 1;
        let revision = self.coach.revision;
        self.coach.page = Some(json!({"title":"正在读取…"}));
        let (who,conv) = self.coach.origin.clone().unwrap_or_else(||(self.owner.who().into(),self.store.read(cx).conv.clone().unwrap_or_default()));
        let msg = self.coach.msg;
        let store = self.store.clone();
        cx.notify();
        cx.spawn(async move |me, cx| {
            loop {
                action["who"]=json!(who);
                action["conv"]=json!(conv);
                action["msg"]=json!(msg);
                let deciding=action["op"]=="resolve";
                let save=match action["op"].as_str(){Some("only")=>Some(("已保存这条记忆","memory")),Some("difficult")=>Some(("已加入复习","learn")),_=>None};
                let task = store.read_with(cx, |s,_| s.post("/v1/coach", action));
                let result=task.await;
                let saved=save.filter(|_|result.is_ok());
                let confirmed=deciding && result.is_ok();
                let page = result.unwrap_or_else(|err| json!({"title":err.text}));
                let next = page["poll"].clone();
                if me.update(cx, |p, cx| {
                    if revision != p.coach.revision { return false; }
                    if confirmed {crate::sound::play("confirm");}
                    if let Some((title,target))=saved{
                        let weak=cx.weak_entity();
                        p.store.update(cx,|s,cx|{
                            s.tell(title,cx);
                            s.notice_action=Some(("查看",Box::new(move|_,cx|cx.defer(move|cx|{
                                weak.update(cx,|p,cx|{p.leave_reading();p.open_coach(target,-1,cx)}).ok();
                            }))));
                        })
                    }
                    p.coach.page=Some(page);
                    cx.notify();
                    true
                }).ok() != Some(true) || !next.is_object() { break; }
                cx.background_executor().timer(Duration::from_millis(2300)).await;
                if me.read_with(cx, |p,_| p.coach.revision).ok() != Some(revision) { break; }
                action=next;
            }
        }).detach();
    }
    pub fn coach_panel(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let page = self.coach.page.as_ref()?;
        let t=theme(cx);
        let mut panel=div().id(("coach",self.coach.revision)).w_full().max_w(px(740.)).mx_auto().max_h(px(325.)).mb(px(8.))
            .bg(t.card).rounded(px(14.)).border_1().border_color(t.line).overflow_y_scroll().px(px(16.)).py(px(8.))
            .text_color(t.text).text_size(px(14.)).line_height(px(21.))
            .child(div().flex().items_center()
                .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(page["title"].as_str()?.to_owned()))
                .when(self.coach.learn,|d|d.child(ui::word("study","打开学习室",t.accent).on_click(cx.listener(|p,_,_,cx|crate::study::open(p.owner,"","",cx)))))
                .child(ui::word("privacy","对话隐私",t.soft).on_click(cx.listener(|p,_,_,cx| p.open_coach("conversation",-1,cx))))
                .child(ui::word("mem","记忆",t.soft).on_click(cx.listener(|p,_,_,cx| p.open_coach("memory",-1,cx))))
                .child(ui::word("close-coach","收起",t.accent).on_click(cx.listener(|p,_,_,cx| {p.close_coach();cx.notify();}))));
        for (i,card) in page["cards"].as_array().into_iter().flatten().enumerate() {
            let mut row=div().border_t_1().border_color(t.line).py(px(8.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(card["title"].as_str().unwrap_or("").to_owned()));
            for field in ["meta","body"] {
                if let Some(text)=card[field].as_str().filter(|s| !s.is_empty()) {
                    row=row.child(div().py(px(3.)).when(field=="meta",|d| d.text_size(px(12.)).text_color(t.soft)).child(text.to_owned()));
                }
            }
            let mut actions=div().flex().flex_wrap().items_center();
            for (j,action) in card["buttons"].as_array().into_iter().flatten().enumerate() {
                let b=action.clone();
                actions=actions.child(ui::word(("action",i*32+j),action["label"].as_str()?.to_owned(),t.accent)
                    .on_click(cx.listener(move |p,_,_,cx| p.request_coach(b.clone(),cx))));
            }
            panel=panel.child(row.child(actions));
        }
        Some(panel)
    }
}
