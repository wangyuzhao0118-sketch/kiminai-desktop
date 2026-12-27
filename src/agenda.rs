//! 客户端直接向配对服务确认一次性提醒，不把编辑或确认伪装成聊天消息。
use crate::{input::{Changed,Enter,Input},md::Block,store::Reply,theme::theme,ui};
use gpui::{prelude::*,*};
use serde_json::{Value,json};

struct Slot { date: Entity<Input>, time: Entity<Input>, text: Entity<Input>, on: bool }
pub struct Agenda {
    owner: crate::Agent,
    pub big: bool,
    source: String,
    title: String,
    slots: Vec<Slot>,
    result: Value,
    busy: bool,
    error: String,
    _subs: Vec<Subscription>,
}
impl Agenda {
    pub fn new(b:Block, r:Reply, cx:&mut Context<Self>) -> Self {
        let source=format!("{}:{}",r.owner.who(),r.id);
        let saved:Value=r.owner.store(cx).read(cx).kept(&format!("agenda:{source}"))
            .and_then(|s|serde_json::from_str(s).ok()).unwrap_or_default();
        let mut subs=Vec::new();
        let mut slots=Vec::new();
        for (i,row) in b.rows.iter().enumerate() {
            let mut field=|label:&'static str, value:&str| {
                let e=cx.new(|cx| {
                    let mut field=Input::new(label,format!("第 {} 项{}",i+1,label),Enter::Next,cx);
                    field.set(value,cx);
                    field
                });
                subs.push(cx.subscribe(&e,|this:&mut Self,_,_:&Changed,cx|this.changed(cx)));
                e
            };
            slots.push(Slot{
                date:field("日期",saved[i]["date"].as_str().unwrap_or(&row[0][..10])),
                time:field("时间",saved[i]["time"].as_str().unwrap_or(&row[0][11..])),
                text:field("提醒内容",saved[i]["text"].as_str().unwrap_or(&row[1])),
                on:saved[i]["on"].as_bool().unwrap_or(true)
            });
        }
        let mut me=Self{owner:r.owner,big:false,source,title:b.text,slots,result:Value::Null,busy:false,error:String::new(),_subs:subs};
        me.request("state",cx);
        me
    }
    fn changed(&mut self,cx:&mut Context<Self>) {
        if self.busy {return;}
        self.result=Value::Null;
        self.error.clear();
        let saved:Vec<_>=self.slots.iter().map(|row|json!({
            "date":row.date.read(cx).e.text,"time":row.time.read(cx).e.text,
            "text":row.text.read(cx).e.text,"on":row.on
        })).collect();
        self.owner.store(cx).update(cx,|s,cx|s.keep(&format!("agenda:{}",self.source),Some(json!(saved).to_string()),cx));
        cx.notify()
    }
    fn request(&mut self,op:&'static str,cx:&mut Context<Self>){
        if self.busy {return;}
        let mut body=json!({"op":op,"source":self.source});
        if op=="accept" {
            let items:Vec<_>=self.slots.iter().filter(|row|row.on).map(|row|json!({
                "when":format!("{} {}",row.date.read(cx).e.text.trim(),row.time.read(cx).e.text.trim()),
                "text":row.text.read(cx).e.text.trim()
            })).collect();
            body["undoable"]=json!(true);
            body["items"]=json!(items);
            body["check"]=self.result["check"].clone();
        }
        self.busy=true;
        self.error.clear();
        let st=self.owner.store(cx);
        let query=st.read(cx).post("/v1/agenda",body);
        let source=self.source.clone();
        let key=format!("agenda:{}",self.source);
        cx.spawn(async move |me,cx|{
            let response=query.await;
            if let Ok(v)=&response && v["state"]=="accepted" && op=="accept" {
                let _=st.update(cx,|s,cx|{
                    crate::sound::play("confirm");
                    let draft=s.kept(&key).map(str::to_owned);
                    s.keep(&key,None,cx);
                    s.tell(format!("已加入日程 · {} 项",v["count"]),cx);
                    if let Some(ticket)=v["ticket"].as_str().map(str::to_owned){
                        let card=me.clone();
                        s.notice_action=Some(("撤销",Box::new(move|s,cx|{
                            let undo=s.post("/v1/agenda",json!({"source":source,"op":"undo","ticket":ticket}));
                            s.tell("正在撤销…",cx);
                            cx.spawn(async move |store,cx|{
                                let result=undo.await;
                                if let Ok(data)=&result && data["state"]=="pending"{
                                    store.update(cx,|s,cx|{
                                        s.keep(&key,draft,cx);s.take_agenda(&data["plans"]);
                                        s.beat+=1;s.tell("已撤销本次新增的提醒",cx);
                                        crate::sound::play("undo")
                                    }).ok();
                                    card.update(cx,|a,cx|{a.result=data.clone();a.error.clear();cx.notify()}).ok();
                                }else{
                                    let error=result.err().map_or_else(||"日程已变化，请刷新查看".to_string(),|e|e.text);
                                    store.update(cx,|s,cx|s.tell(error,cx)).ok();
                                }
                            }).detach();
                        })));
                    }
                    s.take_agenda(&v["plans"]);
                    s.beat+=1;
                    cx.notify();
                });
            }
            me.update(cx,|p,cx|{
                p.busy=false;
                match response {Ok(v)=>p.result=v,Err(e)=>p.error=e.text}
                cx.notify()
            }).ok();
        }).detach();
    }
}
impl Render for Agenda {
    fn render(&mut self,window:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        let t=theme(cx);
        let status=self.result["state"].as_str().unwrap_or("");
        let title=if self.title.is_empty(){"日程建议".to_string()}else{self.title.clone()};
        let mut card=ui::sheet(cx).max_w(px(if self.big {760.}else{610.})).px(px(16.)).py(px(13.)).flex().flex_col().gap(px(9.))
            .child(div().flex().items_center().child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(px(13.)).text_color(if status=="accepted"{t.green}else{t.accent}).child(match status {
                    "accepted"=>format!("已加入 · {} 项",self.result["count"]),
                    "dismissed"=>"已略过".into(),_=>"一次性提醒".into()
                })));
        if !self.error.is_empty() { card=card.child(div().text_color(t.red).text_size(px(14.)).child(self.error.clone())); }
        if status=="dismissed" {
            return card.child(ui::word("reopen","重新查看建议",t.accent).on_click(cx.listener(|p,_,_,cx|p.request("reopen",cx))));
        }
        if status=="accepted" {
            for item in self.result["items"].as_array().into_iter().flatten(){
                let note=if !item["gone"].is_null(){" · 已结束或移除"}else if item["paused"]==true{" · 已暂停"}else{""};
                card=card.child(ui::rule(cx)).child(div().text_size(px(13.)).text_color(t.soft).child(format!("{}{note}",item["rule"].as_str().unwrap_or(""))))
                    .child(div().text_size(px(15.)).child(item["text"].as_str().unwrap_or("").to_owned()));
            }
            return card.child(div().text_size(px(13.)).text_color(t.soft).child("可在「日程」里查看和管理"));
        }
        card=card.child(div().text_size(px(13.)).text_color(t.soft).child("直接修改日期、时间和内容。确认后按服务端当地时间提醒。"));
        for (i,row) in self.slots.iter().enumerate(){
            for input in [&row.date,&row.time,&row.text] {
                if input.read(cx).locked!=self.busy {input.update(cx,|e,_|e.locked=self.busy);}
            }
            let check=ui::word(("include",i),if row.on{"✓ 已选"}else{"○ 略过"},if row.on{t.accent}else{t.soft})
                .flex_none().text_size(px(13.)).on_click(cx.listener(move |p,_,_,cx|{
                    if !p.busy {p.slots[i].on=!p.slots[i].on;p.changed(cx)}
                }));
            card=card.child(ui::rule(cx)).child(div().flex().items_center().flex_wrap().gap(px(7.)).child(check)
                .when(row.on,|d|d.child(div().w(px(118.)).child(ui::field(&row.date,window,cx)))
                    .child(div().w(px(82.)).child(ui::field(&row.time,window,cx))))
                .when(!row.on,|d|d.child(div().flex_1().truncate().text_color(t.soft).child(row.text.read(cx).e.text.clone()))));
            if row.on {card=card.child(ui::field(&row.text,window,cx));}
        }
        if status=="conflict" {
            card=card.child(div().text_color(t.amber).text_size(px(14.)).child(self.result["message"].as_str().unwrap_or("").to_owned()));
        }
        let n=self.slots.iter().filter(|r|r.on).count();
        let ready=!self.busy&&n>0;
        let title=if self.busy{"请稍候…".into()}else if status=="conflict"{"仍然加入".into()}else if n==self.slots.len(){"全部加入日程".into()}else{format!("加入 {n} 项")};
        card.child(div().flex().items_center().justify_between()
            .child(ui::word("dismiss","暂时不用",t.soft).on_click(cx.listener(|p,_,_,cx|p.request("dismiss",cx))))
            .child(ui::button("accept",title,true,ready,cx).when(ready,|d|d.on_click(cx.listener(|p,_,_,cx|p.request("accept",cx))))))
    }
}
