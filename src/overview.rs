//! 首页与配对设备的实时任务。只在主动查看审批时读取对应的请求。
use crate::{chat::Page,day,side::due_text,store::{Todo,s},theme::theme,ui};
use gpui::{prelude::*, *};
use std::time::Duration;
use serde_json::Value;

pub struct Speech { pub key:String, pub child:std::process::Child }
impl Drop for Speech {
    fn drop(&mut self) { self.child.kill().ok(); self.child.wait().ok(); }
}

pub fn headline(tasks:&[Value], fallback:&str) -> String {
    match tasks.first() {
        Some(first) if tasks.len()>1 => format!("{} · 另有 {} 项",s(&first["title"]),tasks.len()-1),
        Some(first) => s(&first["title"]),
        None => fallback.into()
    }
}

impl Page {
    /// 用这位助理在服务端上的声音念；连不上或念不了，就把文字交给系统声音。
    pub fn listen(&mut self,key:&str,source:&str,cx:&mut Context<Self>){
        use std::{io::Write,process::{Command,Stdio}};
        cx.notify();
        if self.speech.take().is_some_and(|s|s.key==key) {return}
        let Some((conv,id))=key.rsplit_once(':') else {return};
        let path=format!("/v1/say?conv={}&id={}",crate::net::quote(conv),crate::net::quote(id));
        let spoken=crate::md::blocks(source).iter().filter(|b|matches!(b.kind,"p"|"quote"|"li"|"h"))
            .map(|b|crate::md::plain(&b.text)).collect::<Vec<_>>().join("\n").replace("[["," ");
        let player=std::env::current_exe().ok().map(|p|p.with_file_name("KimiVoice"));
        let Some(mut child)=player.and_then(|p|Command::new(p).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().ok()) else {
            return self.store.update(cx,|s,cx|s.tell("朗读程序打不开，请重新安装桌面版",cx))
        };
        let Some(mut pipe)=child.stdin.take() else {return};
        crate::windows::hush(self.owner,cx);
        self.speech=Some(Speech{key:key.to_string(),child});
        let to=self.store.read(cx).to.clone();
        let key=key.to_string();
        let work=cx.background_executor().spawn(async move {
            match crate::net::pour(&to,path,&mut pipe) {
                Ok(())=>None,
                Err((true,_))=>Some("声音传到一半断了，可以再点一次".to_string()),
                Err((false,e)) if e.code==409 || spoken.trim().is_empty()=>Some(e.text),
                Err((false,_))=>{
                    pipe.write_all(b"T").and_then(|_|pipe.write_all(spoken.as_bytes())).ok();
                    Some("服务端暂时念不了，先用系统声音".to_string())
                }
            }
        });
        cx.spawn(async move |me,cx| {
            let Some(why)=work.await else {return};
            me.update(cx,|p,cx| if p.speech.as_ref().is_some_and(|s|s.key==key) {
                p.store.update(cx,|s,cx|s.tell(why,cx))
            }).ok();
        }).detach();
    }
    pub fn watch_activity(cx:&mut Context<Self>) {
        cx.spawn(async move |me,cx| loop {
            let Ok(call)=me.read_with(cx,|p,cx|{
                let state=p.store.read(cx);
                (state.paired() && state.online).then(||(state.to.key.clone(),state.get("/v1/activity".into())))
            }) else {break};
            let mut wait=4;
            if let Some((key,req))=call {
                let data=req.await.unwrap_or(Value::Null);
                let Ok(fast)=me.update(cx,|p,cx| {
                    let fast=p.jobs_open || data["tasks"].as_array().is_some_and(|v|!v.is_empty());
                    p.store.update(cx,|state,cx| {
                        if key==state.to.key && state.activity!=data {
                            state.activity=data;
                            cx.notify()
                        }
                    });
                    fast
                }) else {break};
                wait=if fast {3} else {12};
            }
            cx.background_executor().timer(Duration::from_secs(wait)).await;
        }).detach()
    }
    pub fn toggle_jobs(&mut self,cx:&mut Context<Self>) {
        if self.work.cover {self.work.hidden=true}
        self.close_coach();
        self.settings=false;
        self.jobs_open=!self.jobs_open;
        cx.notify()
    }
    pub fn activity_list(&self,cx:&Context<Self>) -> Div {
        let t=theme(cx);
        let state=self.store.read(cx);
        let mut list=div();
        for (i,row) in state.activity_rows().into_iter().enumerate() {
            let other=row["who"]!=self.owner.who();
            let key=s(&row["key"]);
            if row["kind"]=="job" && state.jobs.iter().flatten().any(|j|j.id==key) {continue}
            let mut line=div().id(("activity",i)).flex().items_center().py(px(4.)).gap(px(7.))
                .child(ui::dot(if row["kind"]=="blocked" {t.amber} else {t.accent}))
                .child(div().flex_1().min_w_0().truncate().text_color(t.text).child(s(&row["title"])));
            line=match row["kind"].as_str().unwrap_or("") {
                "blocked" if other => line.child(ui::word("peer-approval",
                    format!("去 {} 确认 ›",self.owner.other().name()),t.accent)
                    .on_click(cx.listener(|p,_,_,cx|crate::windows::show(p.owner.other(),true,cx)))),
                "working" if other => line.child(ui::word("peer-window",
                    format!("查看 {} ›",self.owner.other().name()),t.accent)
                    .on_click(cx.listener(|p,_,_,cx|crate::windows::show(p.owner.other(),false,cx)))),
                "blocked" => line.child(ui::word("check","去确认",t.accent).on_click(cx.listener(move|p,_,_,cx| {
                    p.store.update(cx,|s,cx|{s.hidden=None; cx.notify()})
                }))),
                "working" => line.child(ui::word("cancel","停止",t.red).on_click(cx.listener(move|p,_,_,cx| {
                    p.store.update(cx,|s,cx|if s.status=="working" {s.stop(cx)})
                }))),
                "job" =>
                    line.child(format!("#{}",key.chars().take(5).collect::<String>())).child(ui::word("cancel","停止这项",t.red).on_click(cx.listener(move|p,_,_,cx| {
                        p.store.update(cx,|s,cx|s.cancel_job(&key,cx))
                    }))),
                "review" => line.child(ui::word("status","复核详情",t.accent).on_click(cx.listener(move|p,_,_,cx| p.resume_activity(&row,cx)))),
                "memory"|"learning" => line.child(ui::word("progress","查看",t.accent).on_click(cx.listener(move|p,_,_,cx|
                    p.open_coach(if row["kind"]=="memory" {"memory"} else {"learn"},-1,cx)))),
                _ => line
            };
            list=list.child(line)
        }
        list
    }
    /// 首页的一条待办：点圆圈就是做完，点字看出处
    fn todo_line(&self,i:usize,x:&Todo,going:u8,today:i64,cx:&Context<Self>) -> Stateful<Div> {
        let t=theme(cx);
        let (due,k)=due_text(x,today);
        let due=match x.until() {Some(d) if d<today=>format!("过期 {} 天",today-d),_=>due};
        let picked=going==0 && self.deck.picked.as_ref()==Some(&x.id);
        let id=x.id.clone();
        let small=|s:&str|div().w_full().pt(px(4.)).text_size(px(12.5)).line_height(px(18.)).text_color(t.soft).child(div().line_clamp(4).text_ellipsis().child(s.to_string()));
        div().id(SharedString::from(format!("todo:{}",if x.id.is_empty() {&x.text} else {&x.id}))).relative().flex_none().w_full().py(px(7.)).border_t_1().border_color(t.line)
            .when(going==0 && !x.id.is_empty(),|d|d.child(ui::under("open",format!("{}，{due}",x.text)).aria_expanded(picked).on_click(cx.listener(move|p,_,_,cx|{
                p.deck.picked=if picked {None} else {Some(id.clone())};cx.notify()
            }))))
            .child(div().w_full().flex().items_center().gap(px(6.)).child(self.tick(i,x,going,k,cx).ml(px(-6.)))
                .child(div().flex_1().min_w_0().line_height(px(22.)).when(!picked,|d|d.line_clamp(2).text_ellipsis()).when(going>0,|d|d.line_through().text_color(t.soft)).child(x.text.clone()))
                .when(!due.is_empty(),|d|d.child(div().flex_none().max_w(px(150.)).truncate().text_size(px(13.)).text_color(match k {3|2=>t.red,1=>t.amber,_=>t.soft}).child(due))))
            .when(picked,|d|d.child(div().pl(px(28.)).when(!x.from.is_empty(),|d|d.child(small(&x.from))).when(!x.quote.is_empty(),|d|d.child(small(&x.quote))).child(self.acts(&x.text,cx).ml(px(-8.)))))
    }
    pub fn home(&self,cx:&Context<Self>) -> Stateful<Div> {
        let t=theme(cx);
        let state=self.store.read(cx);
        let (day,min)=day::local(day::now());
        let greet=match min/60 {5..=10=>"早上好",11..=12=>"中午好",13..=17=>"下午好",18..=22=>"晚上好",_=>"夜深了"};
        let opacity=state.kept("ui:art").and_then(|s|s.parse::<f32>().ok()).unwrap_or(1.).clamp(0.,1.);
        let count=state.activity["today"].as_i64().unwrap_or_default();
        let late=state.todo.iter().filter(|x|x.until().is_some_and(|d|d<day)).count();
        let mut overview=vec![day::day_text(day)];
        if count>0 {overview.push(format!("还有 {count} 项日程"))}
        if !state.todo.is_empty() {overview.push(format!("{} 件待办{}",state.todo.len(),if late>0 {format!("，{late} 件过期")} else {String::new()}))}
        let wide=ui::inner(false)>=600.;
        let art=if wide {112.} else {84.};
        let card=||ui::sheet(cx).max_w_full().px(px(16.)).py(px(13.)).shadow_sm();
        let title=|s:&'static str|div().flex_1().font_weight(FontWeight::SEMIBOLD).child(s);
        let mut body=div().w_full().max_w(px(740.)).mx_auto().flex().flex_col().gap(px(12.))
            .child(div().flex_none().mb(px(6.)).flex().items_center().gap(px(18.))
                .child(div().flex_1().min_w_0().child(div().text_size(px(25.)).line_height(px(34.)).font_weight(FontWeight::SEMIBOLD).child(greet.to_string()))
                    .child(div().mt(px(6.)).text_size(px(13.5)).text_color(t.soft).child(overview.join(" · "))))
                .when(opacity>0.,|d|d.child(img(self.portrait.clone()).flex_none().object_fit(ObjectFit::Cover).rounded(px(22.)).opacity(opacity).w(px(art)).h(px(art)))));
        let todo=self.todos(state);
        if !todo.is_empty() {
            let (all,n)=(self.home_all,todo.len());
            body=body.child(card().flex_none().pb(px(5.))
                .child(div().flex().items_center().h(px(24.)).mb(px(7.)).child(title("待办")).when(n>3,|d|d.child(ui::word("all",if all {"收起".to_string()} else {format!("全部 {n} 件")},t.accent).text_size(px(13.)).py(px(3.)).mr(px(-8.))
                    .on_click(cx.listener(|p,_,_,cx|{p.home_all=!p.home_all;cx.notify()})))))
                .children(todo.iter().take(if all {n} else {3}).enumerate().map(|(i,(x,going))|self.todo_line(i,x,*going,day,cx))));
        }
        let mut pair=vec![];
        if !state.upcoming.is_empty() {
            pair.push(card().id("upcoming").role(Role::Button).aria_label("查看全部日程").cursor_pointer().hover(move |s|s.border_color(t.accent))
                .on_click(cx.listener(|p,_,w,cx|p.show_plans(None,w,cx)))
                .child(div().flex().items_center().h(px(24.)).mb(px(5.)).child(title("接下来的日程")).child(div().text_size(px(13.)).text_color(t.accent).font_weight(FontWeight::SEMIBOLD).child("全部")))
                .children(state.upcoming.iter().map(|(at,name)|div().flex().items_center().gap(px(12.)).py(px(4.))
                    .child(div().flex_none().text_color(t.accent).text_size(px(13.)).child(at.clone()))
                    .child(div().flex_1().min_w_0().truncate().child(name.clone())))));
        }
        // 接着上次：最近聊的那段、没练完的、后台刚交的报告
        let line=|id:&'static str,name:String,note:String|div().id(id).role(Role::Button).aria_label(format!("{name}，{note}")).cursor_pointer().mx(px(-8.)).px(px(8.)).py(px(4.)).rounded(px(9.)).hover(move|s|s.bg(t.accent.opacity(0.07)))
            .child(div().truncate().child(name)).child(div().truncate().text_size(px(12.5)).line_height(px(18.)).text_color(t.soft).child(note));
        let mut last=vec![];
        let talks=state.talks.as_deref().unwrap_or(&[]);
        let at=|x:f64|{let (d,m)=day::local(x);let n=day::near(d,day);if n.is_empty() {day::stamp(d,day)} else {format!("{n} {}",day::clock(m))}};
        if state.conv.is_some() && !self.is_blank() {
            let now=talks.iter().find(|x|state.conv.as_ref()==Some(&x.id));
            let name=now.map(|x|x.title.clone()).filter(|x|!x.is_empty()).or_else(||Some(state.title.clone()).filter(|x|!x.is_empty())).unwrap_or_else(||"刚才的对话".into());
            last.push(line("chat",name,now.map_or("对话".into(),|x|format!("对话 · {}",at(x.at)))).on_click(cx.listener(|p,_,_,cx|{p.today=false;cx.notify()})));
        } else if let Some(x)=talks.first() {
            let id=x.id.clone();
            last.push(line("chat",x.title.clone(),format!("对话 · {}",at(x.at))).on_click(cx.listener(move|p,_,_,cx|{
                p.today=false;p.store.update(cx,|s,cx|if s.conv.as_ref()!=Some(&id) {s.open(Some(id.clone()),cx)});cx.notify()
            })));
        }
        let topic=s(&state.activity["topic"]);
        if !topic.is_empty() {
            last.push(line("continue",topic.clone(),"上次的练习".into()).on_click(cx.listener(move|p,_,_,cx|p.practice(&topic,cx))));
        }
        if let Some(j)=state.jobs.iter().flatten().filter(|j|!j.active && j.status!="已停止" && (0..86400).contains(&(day::now() as i64-j.at))).max_by_key(|j|j.at) {
            last.push(line("latest",j.name.clone(),format!("后台报告 · {}",j.status)).on_click(cx.listener(|p,_,_,cx|p.toggle_jobs(cx))));
        }
        if !last.is_empty() {pair.push(card().id("last").child(div().flex().items_center().h(px(24.)).mb(px(5.)).child(title("接着上次"))).children(last))}
        body=body.child(div().flex_none().w_full().flex().gap(px(12.)).when(!wide,|d|d.flex_col()).children(pair.into_iter().map(|d|if wide {d.flex_1().min_w_0()} else {d.flex_none()})));
        div().id("today").size_full().overflow_y_scroll().track_scroll(&self.home_scroll).px(px(24.)).pt(px(if wide {30.} else {18.})).pb(px(16.)).child(body)
    }

    fn volume_at(&self,b:Bounds<Pixels>,x:Pixels,cx:&mut Context<Self>){
        let level=(100.*f32::from(x-b.left())/f32::from(b.size.width).max(1.)).round().clamp(0.,100.) as i32;
        if level!=crate::sound::get(5){ crate::sound::set(5,level);cx.refresh_windows();cx.notify(); }
    }
    pub fn appearance(&self,cx:&Context<Self>) -> Option<Stateful<Div>> {
        if !self.settings {return None}
        let t=theme(cx);
        let state=self.store.read(cx);
        let tab=self.preferences_tab();
        let mut panel=ui::sheet(cx).id("settings").mx_auto().p(px(14.)).mb(px(8.)).max_h(px(382.)).overflow_y_scroll()
            .child(div().flex().items_center().mb(px(8.)).child(div().flex_1().flex().items_center().gap(px(3.))
                .children(["外观与输入","交互音效","快捷键"].into_iter().enumerate().map(|(i,label)|ui::word(("settings-tab",i),label,if tab==i{t.accent}else{t.soft})
                    .when(tab==i,|d|d.bg(t.tint())).on_click(cx.listener(move|p,_,_,cx|{p.set_preferences_tab(i);cx.notify()})))))
                .child(ui::word("close","收起",t.accent).on_click(cx.listener(|p,_,w,cx|{p.settings=false;w.focus(&p.input.focus_handle(cx),cx);cx.notify()}))));
        if tab==2{
            for (label,keys) in [("命令面板","⌘ K"),("输入工具","⌘ /"),("沉浸阅读","⇧ ⌘ F"),("搜索聊天","⌘ F"),("切换角色","⌘ 1   /   ⌘ 2"),("并排或合并","⌘ 3"),("显示或收起左栏","⌘ L"),("新对话","⌘ N")]{
                panel=panel.child(div().flex().items_center().py(px(6.)).px(px(8.)).text_size(px(14.)).child(div().flex_1().child(label)).child(div().text_color(t.soft).child(keys)))
            }
            return Some(panel)
        }
        if tab==0{
        panel=panel.child(div().flex().items_center().px(px(8.)).py(px(6.)).child(div().flex_1().child("本机与远程 Mac"))
            .child(ui::word("setup-service","服务与配对",t.accent).on_click(|_,_,_| crate::store::setup())));
        for (key,name,options) in [
            ("ui:theme","外观",vec![("auto","跟随系统"),("light","浅色"),("dark","深色")]),
            ("ui:art","立绘不透明度",vec![("1","100%"),("0.7","70%"),("0.4","40%"),("0","关闭")]),
            ("ui:reduce","减少动效",vec![("0","关"),("1","开")])
        ] {
            let current=state.kept(key).unwrap_or(options[0].0);
            panel=panel.child(div().id(key).flex().flex_wrap().items_center().py(px(5.))
                .child(div().flex_1().text_color(t.soft).text_size(px(14.)).child(name))
                .children(options.into_iter().map(|(value,label)|ui::word(value,label,if current==value {t.accent}else{t.soft})
                    .when(value==current,|d|d.bg(t.tint()))
                    .on_click(cx.listener(move|p,_,_,cx|{
                        p.store.update(cx,|s,cx|s.keep(key,Some(value.into()),cx));
                        cx.notify()
                    })))));
        }
        let auto=state.kept("ui:suggest")!=Some("0");
        panel=panel.child(ui::rule(cx))
            .child(div().flex().items_center().py(px(5.)).child(div().flex_1().text_color(t.soft).text_size(px(14.)).child("智能输入建议"))
                .children(["关","开"].into_iter().enumerate().map(|(i,label)|ui::word(("suggest",i),label,if auto==(i==1){t.accent}else{t.soft})
                    .when(auto==(i==1),|d|d.bg(t.tint()))
                    .on_click(cx.listener(move|p,_,_,cx|p.store.update(cx,|s,cx|s.keep("ui:suggest",Some(i.to_string()),cx)))))))
            .child(div().text_size(px(12.)).text_color(t.soft).child("⌘K 命令面板   ·   ⌘/ 输入工具   ·   ⇧⌘F 沉浸阅读"));
            return Some(panel)
        }
        use crate::sound;
        let enabled=sound::get(0)!=0;
        let level=sound::get(5);
        for (key,label) in [(0,"交互音效  ·  总开关"),(1,"数学与代码"),(2,"界面操作"),(3,"角色提示"),(4,"极简模式")] {
            if key>0 && !enabled {break}
            let active=sound::get(key)!=0;
            let mut row=div().id(("audio-pref",key as usize)).w_full().flex().flex_none().items_center().py(px(2.))
                .child(div().flex_1().text_color(if key==0 {t.text} else {t.soft}).text_size(px(14.)).child(label));
            if (1..=3).contains(&key) && active && level>0 {
                row=row.child(ui::word("listen","试听",t.accent)
                    .on_click(cx.listener(move|p,_,_,_| sound::preview(key,p.owner))));
            }
            for (index,text) in ["关","开"].into_iter().enumerate(){
                let now=(index==1)==active;
                row=row.child(ui::word(("enabled",index),text,if now {t.accent}else{t.soft})
                    .when(now,|d|d.bg(t.tint()))
                    .on_click(cx.listener(move|_,_,_,cx|{
                        sound::set(key,index as i32); cx.refresh_windows(); cx.notify();
                    })));
            }
            panel=panel.child(row);
            if key==0 && enabled {
                let track=std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
                let pos=track.clone();
                let me=cx.entity();
                let held=self.sound_drag;
                let bar=canvas(move |b,_,_|pos.set(b), move |b,_,window,_| {
                    let y=b.center().y;
                    let x=b.left()+b.size.width*(level as f32/100.);
                    for (end,color) in [(b.right(),t.line),(x,t.accent)] {
                        window.paint_quad(fill(Bounds::from_corners(point(b.left(),y-px(2.)),point(end,y+px(2.))),color).corner_radii(px(2.)));
                    }
                    window.paint_quad(fill(Bounds::new(point(x-px(8.),y-px(8.)),size(px(16.),px(16.))),t.accent).corner_radii(px(8.)).border_widths(px(2.)).border_color(t.card));
                    if held {
                        let m=me.clone();
                        window.on_mouse_event(move |ev:&MouseMoveEvent,phase,_,cx| if phase==DispatchPhase::Bubble {
                            m.update(cx,|p,cx| if p.sound_drag {p.volume_at(b,ev.position.x,cx)});
                        });
                        let m=me.clone();
                        window.on_mouse_event(move |_:&MouseUpEvent,phase,_,cx| if phase==DispatchPhase::Bubble {
                            m.update(cx,|p,cx| {p.sound_drag=false;cx.notify()});
                        });
                    }
                }).size_full();
                panel=panel.child(div().id("volume").w_full().flex().flex_none().items_center().text_size(px(14.))
                    .child(div().text_color(t.soft).child("音效音量"))
                    .child(ui::word("quieter","−",t.accent).on_click(cx.listener(move|_,_,_,cx|{sound::set(5,level-5);cx.refresh_windows();cx.notify()})))
                    .child(div().id("volume-track").role(Role::Slider).aria_label("音效音量").aria_numeric_value(level as f64)
                        .aria_min_numeric_value(0.).aria_max_numeric_value(100.).flex_1().h(px(32.)).px(px(8.)).cursor_pointer()
                        .on_mouse_down(MouseButton::Left,cx.listener(move|p,ev:&MouseDownEvent,_,cx|{
                            p.sound_drag=true;p.volume_at(track.get(),ev.position.x,cx);cx.stop_propagation();cx.notify();
                        })).child(bar))
                    .child(ui::word("louder","＋",t.accent).on_click(cx.listener(move|_,_,_,cx|{sound::set(5,level+5);cx.refresh_windows();cx.notify()})))
                    .child(div().w(px(44.)).text_right().child(format!("{level}%"))));
            }
        }
        if enabled && sound::get(4)!=0 {
            panel=panel.child(div().text_color(t.soft).text_size(px(12.)).child("只保留完成、确认、错误和追问回复。"));
        }
        Some(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::headline;
    #[test] fn compact_status(){
        assert_eq!(headline(&[],"休息"),"休息");
        let active=serde_json::json!({"title":"正在回答"});
        assert_eq!(headline(&[active.clone(),active],"休息"),"正在回答 · 另有 1 项");
    }
}
