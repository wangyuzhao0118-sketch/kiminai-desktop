//! Per-role view state. Transient tools never enter a prompt or shared memory.
use super::*;
use super::composer::Tools;

pub(super) struct Experience {
    pub results:ScrollHandle,pub preferences:usize, pub query:Entity<Input>, pub palette:bool, pub index:usize,
    prior:Option<FocusHandle>,
    pub context:Option<(i64,Point<Pixels>)>,
    pub tools:Tools, pub last:Tools,
    pub immerse:bool, pub chapters:bool, pub drag:Option<f32>,
    pub copied:Option<(String,Instant)>,
}
impl Experience{
    pub fn new(query:Entity<Input>)->Self{
        Self{results:Default::default(),preferences:0,query,palette:false,index:0,prior:None,context:None,tools:Tools::Auto,last:Tools::Auto,
            immerse:false,chapters:false,drag:None,copied:None}
    }
    pub fn reset(&mut self){*self=Self::new(self.query.clone())}
}
const COMMANDS:[(&str,&str,&str);13]=[
    ("沉浸阅读","⇧⌘F","read"),("输入工具","⌘/","tools"),("数学与公式","","math"),("插入矩阵","","matrix"),
    ("代码与语言","","code"),("安排日程","","date"),("搜索聊天","⌘F","search"),("今天与聊天","","home"),
    ("后台任务","","jobs"),("设置与音效","⌘,","settings"),("基米奈","⌘1","kimi"),("Claude","⌘2","claude"),("并排或合并窗口","⌘3","tile"),
];
fn matches(query:&str)->Vec<(&'static str,&'static str,&'static str)>{
    let key=query.trim().to_lowercase();
    COMMANDS.into_iter().filter(|(s,k,id)|s.to_lowercase().contains(&key)||k.to_lowercase().contains(&key)||id.contains(&key)).collect()
}
impl Page{
    pub(super) fn ux_probe(&self,cx:&App){
        eprintln!("ux {:?} {:?} immersive {} palette {} choices {} chapter {} side {:?} saved {}",
            self.owner,self.tools_kind(cx),self.ux.immerse,self.ux.palette,matches(&self.ux.query.read(cx).e.text).len(),self.ux.chapters,self.side_width(cx),self.has_saved(cx))
    }
    pub fn motion(&self,cx:&App)->bool{
        !self.store.read(cx).reduced() && !cx.reduce_motion() && !crate::windows::reduced()
    }
    pub(super) fn rise(&self,d:Div,id:(&'static str,usize),cx:&App)->AnyElement{
        if !self.motion(cx){return d.into_any_element()}
        d.with_animation(id,Animation::new(Duration::from_millis(155)),|b,f|{
            let a=(1.-f).powi(3);
            b.relative().top(px(a*5.)).opacity(1.-a)
        }).into_any_element()
    }
    pub(super) fn close_commands(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.ux.palette=false;
        let focus=self.ux.prior.take().unwrap_or_else(||self.input.focus_handle(cx));
        w.focus(&focus,cx);cx.notify()
    }
    pub(super) fn commands(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.ux.palette{return self.close_commands(w,cx)}
        if self.store.read(cx).current_ask().is_some() || self.input.read(cx).e.marked.is_some(){return}
        self.ux.prior=w.focused(cx);self.ux.palette=true; self.ux.context=None;
        self.ux.index=0;self.ux.results.scroll_to_top_of_item(0);self.menu=None;self.ux.chapters=false;
        self.ux.query.update(cx,|i,cx|i.set("",cx));
        w.focus(&self.ux.query.focus_handle(cx),cx);cx.notify()
    }
    pub(super) fn execute_selected(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.ux.palette && let Some((_,_,id))=matches(&self.ux.query.read(cx).e.text).get(self.ux.index){
            self.run_command(id,w,cx)
        }
    }
    fn run_command(&mut self,id:&str,w:&mut Window,cx:&mut Context<Self>){
        self.close_commands(w,cx);
        if id=="read"{return self.toggle_reading(w,cx)}
        if id=="kimi" {return crate::windows::show(crate::Agent::Kimi,false,cx)}
        if id=="claude" {return crate::windows::show(crate::Agent::Claude,false,cx)}
        if id=="tile" {return crate::windows::toggle(self.owner,cx)}
        self.leave_reading();
        self.talks=false; self.jobs_open=false; self.settings=false;self.close_coach();
        if self.work.cover{self.work.hidden=true}
        match id{
            "search"=>self.go_find(w,cx),
            "settings"=>self.settings=true,
            "jobs"=>self.toggle_jobs(cx),
            "home"=>self.today=!self.today,
            _=>{
                self.today=false;
                self.ux.tools=match id{"math"=>Tools::Math,"matrix"=>Tools::Matrix,"date"=>Tools::Plan,"code"=>Tools::Code,_=>Tools::Choose};
                w.focus(&self.input.focus_handle(cx),cx)
            }
        }
        cx.notify()
    }
    fn select_next(&mut self,down:bool,cx:&mut Context<Self>){
        let count=matches(&self.ux.query.read(cx).e.text).len().max(1);
        self.ux.index=(self.ux.index+if down{1}else{count-1})%count;
        self.ux.results.scroll_to_item(self.ux.index);
        cx.stop_propagation();cx.notify()
    }
    pub(super) fn palette(&self,w:&Window,cx:&Context<Self>)->Option<AnyElement>{
        if !self.ux.palette{return None}
        let t=theme(cx);
        let all=matches(&self.ux.query.read(cx).e.text);
        let count=((f32::from(w.viewport_size().height)-208.)/36.).clamp(3.,8.) as usize;
        let panel=div().w_full().max_w(px(468.)).rounded(px(18.)).shadow_lg().bg(t.sheet).border_1().border_color(t.line).p(px(9.)).occlude()
            .on_mouse_down_out(cx.listener(|p,_,w,cx|p.close_commands(w,cx)))
            .capture_action(cx.listener(|p,_:&crate::input::Up,_,cx|p.select_next(false,cx)))
            .capture_action(cx.listener(|p,_:&crate::input::Down,_,cx|p.select_next(true,cx)))
            .child(div().px(px(10.)).py(px(9.)).child(self.ux.query.clone()))
            .child(ui::rule(cx))
            .when(all.is_empty(),|d|d.child(div().p(px(16.)).text_color(t.soft).child("没有匹配的命令")))
            .child(div().id("results").max_h(px(count as f32*36.)).overflow_y_scroll().track_scroll(&self.ux.results)
              .children(all.iter().enumerate().map(|(i,&(name,shortcut,id))|{
                let selected=i==self.ux.index;
                div().id(("cmd",i)).h(px(36.)).cursor_pointer().flex().items_center().px(px(12.)).rounded(px(9.))
                    .role(Role::Button).aria_label(name).aria_selected(selected)
                    .when(selected,|d|d.bg(t.tint()).text_color(t.accent)).hover(move|d|d.bg(t.tint()))
                    .on_click(cx.listener(move|p,_,w,cx|p.run_command(id,w,cx)))
                    .child(div().flex_1().child(name)).child(div().text_size(px(12.)).text_color(t.soft).child(shortcut))
            }))).child(div().pt(px(9.)).px(px(10.)).text_size(px(12.)).text_color(t.soft)
                .child(format!("↑ ↓ 选择     ↩ 打开     esc 返回        {} 项",all.len())));
        Some(div().id("commands").absolute().inset_0().occlude().bg(black().opacity(0.15)).px(px(20.)).pt(px(68.))
            .flex().justify_center().items_start().child(self.rise(panel,("quick",0),cx)).into_any_element())
    }
    pub(super) fn escape_layer(&mut self,w:&mut Window,cx:&mut Context<Self>)->bool{
        if self.ux.palette {self.close_commands(w,cx)}
        else if self.ux.context.take().is_some(){}
        else if self.ux.chapters {self.ux.chapters=false}
        else if self.escape_aside(w,cx){}
        else if self.ux.immerse{self.toggle_reading(w,cx)}
        else if self.menu.is_none() && !self.settings && !self.jobs_open && !self.talks && !matches!(self.tools_kind(cx),Tools::Auto|Tools::Hidden) && self.input.focus_handle(cx).is_focused(w){
            self.ux.tools=Tools::Hidden
        } else {return false}
        cx.notify();true
    }
    pub fn leave_reading(&mut self){
        self.ux.immerse=false;self.ux.chapters=false
    }
    pub(super) fn toggle_reading(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.ux.palette{self.close_commands(w,cx)}
        if self.ux.immerse{
            self.leave_reading();
            w.focus(&self.input.focus_handle(cx),cx)
        }else{
            if self.rows.is_empty(){return self.store.update(cx,|s,cx|s.tell("有了聊天记录，就能沉浸阅读",cx))}
            self.ux.immerse=true;self.today=false;self.talks=false;self.menu=None;
            self.settings=false;self.jobs_open=false;self.ux.context=None;
            w.focus(&self.focus,cx)
        }
        self.reflow();cx.notify()
    }
    pub(super) fn reading_bar(&self,cx:&Context<Self>)->AnyElement{
        let t=theme(cx);
        let bar=div().flex_none().h(px(50.)).pl(px(88.)).pr(px(8.)).flex().items_center()
            .child(ui::word("contents","目录 ⌄",t.accent).on_click(cx.listener(|p,_,_,cx|{p.ux.chapters=!p.ux.chapters;cx.notify()})))
            .child(div().min_w_0().flex_1().text_size(px(13.)).truncate().text_color(t.soft).child(self.owner.name()))
            .when(self.has_saved(cx),|d|d.child(ui::word("back-mark","回书签",t.soft)
                .on_click(cx.listener(|p,_,_,cx|p.bookmark(true,cx)))))
            .child(ui::word("set-mark","记位置",t.soft).on_click(cx.listener(|p,_,_,cx|p.bookmark(false,cx))))
            .child(ui::word("exit-reading","退出",t.accent).tooltip(ui::tip("退出沉浸阅读  esc")).on_click(cx.listener(|p,_,w,cx|p.toggle_reading(w,cx))));
        self.rise(bar,("reading",0),cx)
    }
    pub(super) fn chapters(&self,cx:&Context<Self>)->Option<AnyElement>{
        if !self.ux.immerse || !self.ux.chapters{return None}
        let t=theme(cx);
        let current=self.list.logical_scroll_top().item_ix;
        let mut rows=Vec::new();
        let mut list=div().id("chapters").max_h(px(340.)).overflow_y_scroll();
        let nearby=self.rows.iter().enumerate().skip(current).find(|(_,r)|matches!(r.body, Body::Hers(..)))
            .or_else(||self.rows.iter().enumerate().take(current).rev().find(|(_,r)|matches!(r.body,Body::Hers(..))));
        if let Some((_,Row{key,body:Body::Hers(parts,..),..}))=nearby{
            let has_titles=parts.iter().filter(|p|p.b.kind=="h").count()>1;
            let mut last=0;
            for (i,p) in parts.iter().enumerate(){
                if !matches!(p.view,View::Text(_)|View::Mark(..)|View::Code(_)|View::Quote(_)){continue}
                let label=match p.b.kind{
                    "h"=>p.b.text.clone(),"math"=>format!("公式  {}",p.b.text),
                    "code"=>format!("代码  {}",p.b.text),
                    _ if rows.is_empty()||(!has_titles && i-last>=6)=>p.b.text.clone(),_=>continue
                };
                last=i;
                rows.push((key.clone(),i,label.lines().next().unwrap_or("").chars().take(35).collect::<String>()));
            }
        }
        if rows.is_empty(){list=list.child(div().p(px(10.)).child("滚动到一条文字回答后打开目录"))}
        for (k,(row,i,name)) in rows.into_iter().enumerate(){
            list=list.child(ui::word(("chapter",k),format!("{}   {}",k+1,name),t.text).w_full().truncate()
                .on_click(cx.listener(move|p,_,_,cx|{p.ux.chapters=false;p.jump_to(row.clone(),i,cx)})))
        }
        Some(ui::menu(cx).top(px(47.)).left(px(76.)).w(px(286.)).child(list)
            .on_mouse_down_out(cx.listener(|p,_,_,cx|{p.ux.chapters=false;cx.notify()})).into_any_element())
    }
    pub(super) fn copy_done(&mut self,key:String,cx:&mut Context<Self>){
        let now=Instant::now();
        self.ux.copied=Some((key,now));cx.notify();
        cx.spawn(async move|me,cx|{
            cx.background_executor().timer(Duration::from_millis(1250)).await;
            me.update(cx,|p,cx|if p.ux.copied.as_ref().is_some_and(|x|x.1==now){p.ux.copied=None;cx.notify()}).ok();
        }).detach()
    }
    pub(super) fn context_menu(&self,w:&Window,cx:&Context<Self>)->Option<AnyElement>{
        let (id,at)=self.ux.context?;
        let s=self.store.read(cx);
        let msg=s.items.iter().find(|m|m.id==id)?;
        let text=Arc::new(msg.text.clone());
        let key=format!("{}:{id}",self.conv.as_deref().unwrap_or(""));
        let t=theme(cx);
        let x=f32::from(at.x).min(f32::from(w.viewport_size().width)-190.).max(8.);
        let y=f32::from(at.y).min(f32::from(w.viewport_size().height)-204.).max(8.);
        let mut menu=ui::menu(cx).left(px(x)).top(px(y)).w(px(180.))
            .on_mouse_down_out(cx.listener(|p,_,_,cx|{p.ux.context=None;cx.notify()}));
        for (i,name) in ["复制全文","引用到输入框","局部追问",if self.ux.immerse{"结束沉浸阅读"}else{"沉浸阅读   ⇧⌘F"},"更多学习操作…"].into_iter().enumerate(){
            let value=text.clone();let row=key.clone();
            menu=menu.child(ui::word(("context",i),name,t.text).w_full().on_click(cx.listener(move|p,_,w,cx|{
                p.ux.context=None;
                match i{
                    0=>{cx.write_to_clipboard(ClipboardItem::new_string((*value).clone()));p.copy_done(row.clone(),cx);p.store.update(cx,|s,cx|s.tell("已复制全文",cx))},
                    1|2=>{
                        p.picked(&value,"对话".into(),at,cx);
                        if i==1{p.ask(w,cx)}else{p.open_aside(w,cx)}
                    }
                    3=>p.toggle_reading(w,cx),
                    _=>{p.leave_reading(); p.open_coach("turn",id,cx)}
                }
                cx.notify()
            })))
        }
        Some(menu.into_any_element())
    }
    pub(super) fn notice(&self,cx:&Context<Self>)->Option<AnyElement>{
        let s=self.store.read(cx);
        let (text,n)=s.notice.as_ref()?;
        let name=s.notice_action.as_ref().map(|v|v.0);
        let id=*n;
        let t=theme(cx);
        let error=["失败","无法","不能","错误","不成功","连不上","不了","出错"].iter().any(|k|text.contains(k));
        let d=div().occlude().shadow_md().rounded(px(16.)).border_1().border_color(t.line).bg(t.sheet)
            .px(px(12.)).py(px(5.)).flex().items_center().gap(px(7.)).text_size(px(13.)).max_w(px(470.)).mx_auto()
            .child(ui::dot(if error {t.red}else{t.accent})).child(div().min_w_0().max_h(px(100.)).overflow_hidden().child(text.clone()))
            .when_some(name,|d,name|d.child(ui::word("notice-action",name,t.accent).on_click(cx.listener(move|p,_,_,cx|{
                p.store.update(cx,|s,cx|{
                    if s.notice.as_ref().is_some_and(|v|v.1==id) && let Some((_,action))=s.notice_action.take(){
                        s.notice=None;action(s,cx);cx.notify()
                    }
                })
            }))))
            .child(ui::word("dismiss","×",t.soft).aria_label("关闭提示").on_click(cx.listener(|p,_,_,cx|p.store.update(cx,|s,cx|{s.notice=None;s.notice_action=None;cx.notify()}))));
        Some(div().absolute().left(px(16.)).right(px(16.)).flex().justify_center().map(|d|if self.ux.immerse{d.bottom(px(16.))}else{d.top(px(66.))}).child(self.rise(d,("notice",id as usize),cx)).into_any_element())
    }
    pub(super) fn side_width(&self,cx:&App)->f32{
        self.ux.drag.or_else(||self.store.read(cx).kept("ui:side").and_then(|x|x.parse::<f32>().ok()).filter(|x|x.is_finite())).unwrap_or(LEFT).clamp(202.,356.)
    }
    pub(super) fn resize_side(&self,left:f32,max:f32,cx:&Context<Self>)->AnyElement{
        let t=theme(cx);
        let me=cx.entity();
        div().id("side-grip").absolute().left(px(left-4.)).top(px(50.)).bottom_0().w(px(8.)).occlude()
            .cursor(CursorStyle::ResizeLeftRight).hover(move|s|s.bg(t.tint()))
            .tooltip(ui::tip("拖动调整左栏，双击恢复默认宽度"))
            .on_mouse_down(MouseButton::Left,cx.listener(move|p,e:&MouseDownEvent,_,cx|{
                if e.click_count==2{p.ux.drag=None;p.store.update(cx,|s,cx|s.keep("ui:side",None,cx))}
                else {p.ux.drag=Some(left)}
                cx.notify();cx.stop_propagation()
            }))
            .child(canvas(|_,_,_|(),move|_,_,w,_|{
                let m=me.clone();
                w.on_mouse_event(move|e:&MouseMoveEvent,phase,_,cx|{
                    if phase==DispatchPhase::Capture && e.pressed_button==Some(MouseButton::Left) && m.read(cx).ux.drag.is_some(){m.update(cx,|p,cx|{
                        let x=f32::from(e.position.x).round().clamp(202.,max);
                        if p.ux.drag.is_some()&&p.ux.drag!=Some(x){p.ux.drag=Some(x);cx.notify()}
                    })}
                });
                w.on_mouse_event(move|_:&MouseUpEvent,phase,_,cx|{
                    if phase==DispatchPhase::Capture && me.read(cx).ux.drag.is_some(){me.update(cx,|p,cx|{
                        if let Some(x)=p.ux.drag.take(){
                            p.store.update(cx,|s,cx|s.keep("ui:side",Some(x.to_string()),cx));cx.notify()
                        }
                    })}
                })
            }).absolute().size_0()).into_any_element()
    }
    pub(super) fn progress(&self,cx:&App)->Option<String>{
        let s=self.store.read(cx);
        if !s.online||s.status!="working"{return None}
        let step=s.items.iter().rev().take_while(|it|it.role!="me").find(|it|it.role=="steps")?.steps.last()?;
        let tags=["看 ","打开 ","检索","搜索","浏览","网页","读取","查看文件","阅读","查找","读取文件","WebSearch","WebFetch","Read "];
        if tags.iter().any(|k|step.contains(k)){
            Some(step.chars().take(55).collect())
        }else{None}
    }
    pub(super) fn beacon(&self,color:Hsla,working:bool,done:bool,cx:&App)->AnyElement{
        let dot=ui::dot(color);
        if self.motion(cx)&&working {
            dot.with_animation("activity",Animation::new(Duration::from_millis(1700)).repeat(),
                |d,t|d.opacity(0.72+0.28*(t*std::f32::consts::TAU).cos())).into_any_element()
        }else if done && self.motion(cx){
            dot.with_animation("finished",Animation::new(Duration::from_millis(210)),|d,t|d.opacity(0.34+0.66*t)).into_any_element()
        }else{dot.into_any_element()}
    }
}
#[cfg(test)] mod tests {
    #[test] fn search_both_languages(){
        assert_eq!(super::matches("CLAUDE")[0].2,"claude");
        assert_eq!(super::matches("矩阵")[0].2,"matrix");
        assert!(super::matches("…xxx").is_empty())
    }
}
