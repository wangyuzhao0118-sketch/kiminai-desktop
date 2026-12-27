//! An anchored selection popover. Its input, request and conversation never
//! pass through Store::send or the main editor.
use super::*;
use serde_json::json;

struct Turn {
    question: String,
    answer: String,
    body: Entity<Rich>,
}
pub(super) struct Aside {
    input: Entity<Input>,
    quote: String,
    at: Point<Pixels>,
    folded: bool,
    clipped: bool,
    turns: Vec<Turn>,
    pending: Option<String>,
    error: Option<String>,
    generation: u64,
    index: usize,
}
impl Aside {
    pub(super) fn new(input:Entity<Input>) -> Self {
        Self { input, quote:String::new(),at:Default::default(),folded:false,clipped:false,
            turns:vec![],pending:None,error:None,generation:0,index:0 }
    }
    pub(super) fn clear(&mut self,cx:&mut App) {
        self.generation+=1;
        self.quote.clear();
        self.turns.clear();
        self.pending=None;
        self.index=0;
        self.error=None;
        self.folded=false;
        self.input.update(cx,|i,cx|i.set("",cx));
    }
    pub(super) fn probe(&self) {
        eprintln!("aside quote={} answers={} pending={} folded={} error={}",
            self.quote.len(),self.turns.len(),self.pending.is_some(),self.folded,self.error.is_some());
    }
}

fn short(s:&str,n:usize)->String {
    let mut chars=s.chars().map(|c|if c.is_whitespace(){' '}else{c});
    let mut v=chars.by_ref().take(n).collect::<String>();
    if chars.next().is_some(){v.push('…')}
    v
}
impl Page {
    pub fn rephrase(&mut self,w:&mut Window,cx:&mut Context<Self>){
        self.open_aside(w,cx);
        self.aside.input.update(cx,|input,cx|{
            if input.e.text.is_empty() {input.set("请换一种更直观的方式解释这段。",cx)}
        })
    }
    pub fn open_aside(&mut self, w:&mut Window,cx:&mut Context<Self>) {
        let Some(k)=self.tray.pick.take() else {return};
        if self.aside.quote!=k.quote.text {
            self.aside.clear(cx);
            self.aside.quote=k.quote.text.clone();
        }
        self.aside.clipped=k.quote.text.ends_with("……");
        self.aside.at=k.at;
        self.aside.folded=false;
        crate::sound::play("open");
        w.focus(&self.aside.input.focus_handle(cx),cx);
        cx.notify()
    }
    fn fold_aside(&mut self,fold:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.aside.folded=fold;
        let target=if fold {&self.input} else {&self.aside.input};
        w.focus(&target.focus_handle(cx),cx);
        cx.notify()
    }
    pub(super) fn escape_aside(&mut self,w:&mut Window,cx:&mut Context<Self>) -> bool {
        if self.tray.pick.take().is_some() {cx.notify(); return true}
        if self.aside.quote.is_empty() || self.aside.folded {return false}
        self.fold_aside(true,w,cx);
        true
    }
    pub(super) fn ask_aside(&mut self,q:&str,cx:&mut Context<Self>) {
        let a=&mut self.aside;
        let q=q.trim();
        if q.is_empty() || a.quote.is_empty() || a.pending.is_some() {return}
        a.generation+=1;
        let generation=a.generation;
        let question=q.to_owned();
        a.pending=Some(question.clone());
        a.error=None;
        let turns:Vec<_>=a.turns.iter().map(|t|json!([t.question,t.answer])).collect();
        let data=json!({"op":"aside","who":self.owner.who(),"question":q,"quote":a.quote,"thread":turns});
        let to=self.store.read(cx).to.clone();
        if a.input.read(cx).e.text.trim()==q {a.input.update(cx,|i,cx|i.set("",cx))}
        cx.notify();
        cx.spawn(async move |me,cx| {
            let result=crate::net::json(to,"/v1/coach".into(),Some(data),200).await;
            me.update(cx,|p,cx|{
                let a=&mut p.aside;
                if a.generation!=generation {return}
                a.pending=None;
                match result {
                    Ok(v) if v["answer"].as_str().is_some_and(|s| !s.trim().is_empty())=>{
                        if !p.bound.is_empty() { crate::sound::role(p.owner,"aside"); }
                        let answer=crate::store::s(&v["answer"]);
                        let body=cx.new(|cx| Rich::new(&answer,14.,true,cx));
                        if a.turns.len()>=3 {a.turns.remove(0);}
                        a.index=a.turns.len();
                        a.turns.push(Turn{question,answer,body});
                    }
                    other=>{
                        a.error=Some(other.err().map_or_else(||"没有收到解释，按回车重试".into(),|e|e.text));
                        if a.input.read(cx).e.text.is_empty() {a.input.update(cx,|i,cx|i.set(&question,cx))}
                    }
                }
                cx.notify()
            }).ok();
        }).detach();
    }
    pub(super) fn aside_panel(&self, left:f32, all:Size<Pixels>, cx:&mut Context<Self>) -> Option<AnyElement> {
        let a=&self.aside;
        if a.quote.is_empty() || self.today || self.talks || self.store.read(cx).current_ask().is_some(){return None}
        let t=theme(cx);
        if a.folded {
            let label=if a.pending.is_some() {"正在解释…"} else if a.turns.is_empty() {"继续追问"} else {"展开追问"};
            return Some(div().absolute().left(px(left+14.)).bottom(px(98.)).rounded_full()
                .bg(t.sheet).shadow_md().border_1().border_color(t.line).occlude().px(px(5.))
                .child(ui::word("unfold-aside",label,t.accent)
                    .on_click(cx.listener(|p,_,w,cx|p.fold_aside(false,w,cx)))).into_any_element())
        }
        let w=(f32::from(all.width)-left-28.).clamp(280.,440.);
        let h=f32::from(all.height);
        let x=(f32::from(a.at.x)-w*0.38).clamp(left+10.,(f32::from(all.width)-w-12.).max(left+10.));
        let max_h=(h-100.).clamp(250.,385.);
        let y=f32::from(a.at.y);
        let y=if y+max_h+20.<=h {y+16.} else {(y-max_h-18.).max(54.)};
        let turn=a.turns.get(a.index);
        let busy=a.pending.is_some();
        let preview=short(&a.quote,((w-55.)/13.) as usize);
        let mut body=div().id(("explanation",a.generation as usize*4+a.index)).max_h(px(max_h-171.))
            .overflow_y_scroll().text_size(px(14.)).line_height(px(22.)).py(px(4.));
        if let Some(s)=&a.error {
            body=body.child(div().text_color(t.red).child(s.clone()))
        } else if let Some(q)=&a.pending {
            body=body.child(div().text_color(t.soft).child(short(q,48))).child("正在解释…")
        } else if let Some(turn)=turn {
            body=body.child(div().font_weight(FontWeight::SEMIBOLD).mb(px(3.)).child(turn.question.clone()))
                .child(turn.body.clone());
        } else {
            body=body.child(div().flex().items_center().gap(px(6.))
                .child(ui::chip("why","解释这一步",false,cx).on_click(cx.listener(|p,_,_,cx|p.ask_aside("请解释这一步，为什么可以这样做？",cx))))
                .child(ui::chip("example","举个例子",false,cx).on_click(cx.listener(|p,_,_,cx|p.ask_aside("请用一个小例子解释这里。",cx)))));
        }
        let panel=div().id("aside").absolute().top(px(y)).left(px(x)).w(px(w)).occlude()
            .bg(t.sheet).border_1().border_color(t.edge).shadow_lg().rounded(px(18.)).p(px(13.))
            .child(div().flex().items_center()
                .child(div().flex_1().min_w_0().text_color(t.accent).font_weight(FontWeight::SEMIBOLD).child(format!("{} · 追问",self.owner.name())))
                .when(!busy && a.turns.len()>1,|d|d
                    .when(a.index>0,|d|d.child(ui::round("prev-turn","上一问",Icon::Left,cx).on_click(cx.listener(|p,_,_,cx|{p.aside.index=p.aside.index.saturating_sub(1);cx.notify()}))))
                    .child(div().text_size(px(12.)).text_color(t.soft).child(format!("{}/{}",a.index+1,a.turns.len())))
                    .when(a.index+1<a.turns.len(),|d|d.child(ui::round("next-turn","下一问",Icon::Right,cx).on_click(cx.listener(|p,_,_,cx|{p.aside.index+=1;cx.notify()})))))
                .child(ui::word("fold-aside","收起",t.soft).on_click(cx.listener(|p,_,w,cx|p.fold_aside(true,w,cx))))
                .child(ui::round("close-aside","关闭追问",Icon::Close,cx).on_click(cx.listener(|p,_,w,cx|{
                    p.aside.clear(cx);w.focus(&p.input.focus_handle(cx),cx);cx.notify()
                }))))
            .child(div().border_l_2().border_color(t.accent).pl(px(9.)).mt(px(4.)).mb(px(7.)).truncate()
                .text_color(t.soft).text_size(px(13.)).child(preview))
            .child(body)
            .child(div().mt(px(8.)).rounded(px(12.)).bg(t.card).border_1().border_color(t.line)
                .flex().items_center().pl(px(10.)).pr(px(4.)).py(px(3.))
                .child(div().flex_1().min_w_0().child(a.input.clone()))
                .child(ui::round("send-aside","发送追问",Icon::Up,cx)
                    .map(|d|if busy{d.opacity(0.35)}else{d.on_click(cx.listener(|p,_,_,cx|{
                        let s=p.aside.input.read(cx).e.text.clone();p.ask_aside(&s,cx)
                    }))})))
            .child(div().mt(px(6.)).text_size(px(11.5)).text_color(t.soft).child(if a.clipped {"只用选区前 2500 字和最近三轮追问"} else {"只用选区和最近三轮追问，不写入主对话"}))
            ;
        let dy=if y>f32::from(a.at.y){-7.}else{7.};
        Some(if !self.motion(cx){panel.into_any_element()}else{
            panel.with_animation(("aside-in",a.generation as usize),Animation::new(Duration::from_millis(170)),
                move|d,f|{let k=(1.-f).powi(3);d.opacity(1.-k).top(px(y+k*dy))}).into_any_element()
        })
    }
}
