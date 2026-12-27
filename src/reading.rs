//! Anchor to the first visible text line. GPUI's item offset alone is
//! insufficient for multi-screen replies when a window changes width.
use super::*;
use crate::session;
use serde_json::{Value,json};

#[derive(Clone, Debug, PartialEq)]
struct Mark {
    row: String,
    offset: f32,
    line: Option<(usize,usize,f32)>, // paragraph, UTF-8 byte, line top relative to viewport
}
impl Mark {
    fn encode(&self) -> Value { json!([self.row,self.offset,self.line]) }
    fn decode(v:&Value) -> Option<Self> {
        let row=v[0].as_str()?.to_owned();
        let offset=v[1].as_f64()? as f32;
        if row.len()>256 || !(0.0..=1e8).contains(&offset) { return None }
        let line=serde_json::from_value::<(usize,usize,f32)>(v[2].clone()).ok()
            .filter(|(_,_,y)| y.is_finite() && y.abs()<5000.);
        Some(Self{row,offset,line})
    }
}

#[derive(Default)]
pub(super) struct Reading {
    key: String,
    mark: Option<Mark>,
    reflow: bool,
    seeking: bool,
    before: Option<i64>,
    seen: i64,
    home: Option<bool>,
    pub(super) badge: Option<String>,
}

fn text(part:&Part) -> Option<&Entity<Rich>> {
    match &part.view {
        View::Text(r)|View::Mark(_,_,r)|View::Code(r)|View::Quote(r) => Some(r),
        _ => None,
    }
}
fn anchor_text(row:&Row, i:usize) -> Option<&Entity<Rich>> {
    match &row.body {
        Body::Mine(r,_) => Some(r),
        Body::Hers(parts,..) => parts.get(i).and_then(text),
        _=>None
    }
}
fn first_line(row:&Row, y:Pixels, cx:&App) -> Option<(usize,usize,f32)> {
    let point = |r:&Entity<Rich>,i| {
        let r=r.read(cx);
        if r.seen!=crate::rich::frame() || r.bounds.bottom()<=y { return None }
        let (byte,top)=r.reading_line(y)?;
        Some((i,byte,f32::from(top-y)))
    };
    match &row.body {
        Body::Mine(r,_) => point(r,0),
        Body::Hers(parts,..) => parts.iter().enumerate().find_map(|(i,p)| point(text(p)?,i)),
        _ => None,
    }
}

impl Page {
    pub(super) fn jump_to(&mut self,row:String,index:usize,cx:&mut Context<Self>){
        let Some(i)=self.rows.iter().position(|r|r.key==row) else{return};
        self.goto_mark(Mark{row,offset:0.,line:Some((index,0,0.))},i,cx);
    }
    fn goto_mark(&mut self,mark:Mark,i:usize,cx:&mut Context<Self>){
        self.near.take();self.reading.seeking=false;
        self.list.scroll_to(ListOffset{item_ix:i,offset_in_item:px(mark.offset)});
        self.reading.mark=Some(mark); self.reading.reflow=true;
        cx.notify()
    }
    pub(super) fn has_saved(&self,cx:&App)->bool{
        Mark::decode(&session::get(&self.reading.key,cx)["bookmark"]).is_some()
    }
    pub(super) fn bookmark(&mut self,restore:bool,cx:&mut Context<Self>){
        let key=self.reading.key.clone();
        let before=session::get(&key,cx)["bookmark"].clone();
        if restore {
            if let Some(mark)=Mark::decode(&before){
                if let Some(i)=self.rows.iter().position(|r|r.key==mark.row){
                    self.goto_mark(mark,i,cx);
                } else {
                    self.reading.mark=Some(mark); self.reading.seeking=true;
                    self.reading.before=None;self.near.take();self.align_history(true,cx);
                }
            }
            return
        }
        let top=self.list.logical_scroll_top();
        let mark=self.reading.mark.clone().or_else(||self.rows.get(top.item_ix).map(|r|Mark{row:r.key.clone(),offset:f32::from(top.offset_in_item),line:None}));
        if let Some(mark)=mark && !key.is_empty(){
            let stored=mark.encode();
            session::set(&key,"bookmark",stored.clone(),cx);
            self.store.update(cx,move|s,cx| {
                s.tell("已保存阅读位置",cx);
                s.notice_action=Some(("撤销",Box::new(move|s,cx|{
                    if session::get(&key,cx)["bookmark"]==stored {
                        session::set(&key,"bookmark",before,cx);s.tell("已撤销保存",cx)
                    }
                })))
            })
        }
    }
    pub(super) fn checkpoint_screen(&mut self,cx:&mut App) {
        let r=&mut self.reading;
        if !r.key.is_empty() && r.home!=Some(self.today) {
            r.home=Some(self.today);
            session::set(&r.key,"home",json!(self.today),cx);
        }
    }
    pub(super) fn checkpoint_draft(&self,cx:&mut App) {
        if !self.reading.key.is_empty() {
            let draft = json!(self.input.read(cx).e.text);
            session::set(&self.reading.key,"draft",draft,cx);
        }
    }
    pub(super) fn change_conversation(&mut self,cx:&mut Context<Self>) {
        self.checkpoint_draft(cx);
        self.near.take();
        let s=self.store.read(cx);
        let latest=s.items.last().map_or(-1,|i| i.id);
        let key = s.conv.as_ref().map(|id| format!("{}:{id}",self.owner.who())).unwrap_or_default();
        let v=session::get(&key,cx);
        let mark=Mark::decode(&v["mark"]);
        if self.conv.is_none() && v["home"]==false {self.today=false}
        let draft=v["draft"].as_str().unwrap_or("");
        if self.conv.is_some() || self.input.read(cx).e.text.is_empty() {
            self.input.update(cx,|input,cx| input.set(draft,cx));
        }
        self.reading=Reading { key, seeking:mark.is_some(), mark, seen:v["seen"].as_i64()
            .unwrap_or(latest), ..Default::default() };
        self.list.set_follow_mode(FollowMode::Tail);
        self.list.scroll_to_end();
    }
    pub(super) fn align_history(&mut self, changed:bool, cx:&mut Context<Self>) {
        let s=self.store.read(cx);
        let mut fetch=false;
        let r=&mut self.reading;
        if r.seeking && self.near.take().is_some() { r.seeking=false; r.mark=None; }
        if (changed || r.seeking) && let Some(mark)=&r.mark {
            if let Some(i)=self.rows.iter().position(|row| row.key==mark.row) {
                if r.seeking || r.reflow {
                    self.list.scroll_to(ListOffset{item_ix:i, offset_in_item:px(mark.offset)});
                    r.reflow=true;
                }
                r.seeking=false;
            } else if r.seeking && s.older && !s.loading && let Some(first)=s.items.first()
                && mark.row.rsplit_once(':').and_then(|(_,id)|id.parse::<i64>().ok()).is_some_and(|id|id<first.id)
                && r.before!=Some(first.id) {
                r.before=Some(first.id);
                fetch=true;
            } else if !s.loading {
                r.seeking=false; r.mark=None;
            }
        }
        let latest=s.items.last().map_or(-1,|i|i.id);
        if !r.seeking && r.mark.is_none() && self.list.is_following_tail() && !self.today {
            r.seen=latest;
        }
        let mut news=s.items.iter().rev().take_while(|i| i.id>r.seen)
            .filter(|i| matches!(i.role.as_str(),"her"|"me"|"task"));
        r.badge=news.next().map(|i| {
            let n=1+news.count();
            let preview:String=i.text.chars().take(13).map(|c|if c.is_whitespace(){' '}else{c}).collect();
            format!("{n} 条新消息  {preview}  ↓")
        });
        if fetch {
            let store=self.store.clone();
            let conv=self.conv.clone();
            cx.defer(move |cx| store.update(cx, |s,cx| if s.conv==conv && s.older {s.more(cx)}));
        }
    }
    fn record_position(&mut self,b:Bounds<Pixels>,cx:&mut Context<Self>) {
        let r=&mut self.reading;
        if r.seeking || r.key.is_empty() { return }
        let pos=self.list.logical_scroll_top();
        let mut mark=if self.list.is_following_tail() || self.list.is_scrolled_to_end()==Some(true) {None}
            else { self.rows.get(pos.item_ix).map(|row| Mark {
                row:row.key.clone(), offset:f32::from(pos.offset_in_item).max(0.),
                line:first_line(row,b.top(),cx),
            }) };
        // Retain the original character while it stays on the same visual
        // line, so dragging a window wider and back cannot drift by a row.
        if let (Some(old),Some(next),Some(row))=(&r.mark,&mut mark,self.rows.get(pos.item_ix))
            && old.row==next.row && let Some((index,byte,y))=old.line
            && let Some(text)=anchor_text(row,index)
            && let Some(top)=text.read(cx).line_top(byte)
            && (f32::from(top-b.top())-y).abs()<=0.51 {
            next.line=old.line;
        }
        if mark.is_none() {
            r.seen=self.store.read(cx).items.last().map_or(-1,|i| i.id);
            if r.badge.take().is_some() {cx.notify()}
        }
        if mark!=r.mark {
            r.mark=mark;
            session::set(&r.key,"mark",r.mark.as_ref().map_or(Value::Null,Mark::encode),cx);
            session::set(&r.key,"seen",json!(r.seen),cx);
        }
        r.reflow=false;
    }
    pub(super) fn reading_probe(&self) {
        eprintln!("anchor {:?} unread {}",self.reading.mark,self.reading.badge.is_some());
    }
    pub(super) fn reflow(&mut self) {
        if self.near.take().is_none() && self.reading.mark.is_some() {self.reading.reflow=true}
    }
}

pub(super) struct Transcript(pub Entity<Page>, pub List);

impl Element for Transcript {
    type RequestLayoutState=();
    type PrepaintState=ListPrepaintState;
    fn id(&self)->Option<ElementId>{None}
    fn source_location(&self)->Option<&'static std::panic::Location<'static>>{None}
    fn request_layout(&mut self,id:Option<&GlobalElementId>,ins:Option<&InspectorElementId>,w:&mut Window,cx:&mut App)->(LayoutId,()){
        self.1.request_layout(id,ins,w,cx)
    }
    fn prepaint(&mut self,id:Option<&GlobalElementId>,ins:Option<&InspectorElementId>,b:Bounds<Pixels>,state:&mut (),w:&mut Window,cx:&mut App)->ListPrepaintState {
        let page=self.0.read(cx);
        let list=page.list.clone();
        let old=list.logical_scroll_top();
        let prior=list.viewport_bounds();
        let rewrap=prior.size.width!=b.size.width || page.reading.reflow;
        let target=if !page.reading.seeking && !list.is_following_tail()
            && let Some(mark)=&page.reading.mark
            && (rewrap || px(mark.offset)==old.offset_in_item)
            && page.rows.get(old.item_ix).is_some_and(|row|row.key==mark.row) {
            mark.line
        } else {None};
        let correction=target.and_then(|(i,byte,y)|{
            if matches!(self.0.read(cx).rows[old.item_ix].body,Body::Cold(_)) {
                self.0.update(cx, |p,cx|p.load_row(old.item_ix,cx));
            }
            let text=anchor_text(&self.0.read(cx).rows[old.item_ix],i)?;
            Some((text.clone(),byte,y))
        });
        // A width change can make the old offset fall beyond this message.
        // Measure from its start in that case. Otherwise keep the ordinary
        // prepaint unless an image or formula actually moved the text.
        let layout=if let Some((text,byte,y))=correction {
            if rewrap {list.scroll_to(ListOffset{item_ix:old.item_ix,offset_in_item:px(0.)});}
            let result=w.transact(|w|{
                let layout=self.1.prepaint(id,ins,b,state,w,cx);
                let rich=text.read(cx);
                let base=if rewrap {px(0.)} else {old.offset_in_item};
                let offset=if rich.seen==crate::rich::frame() {
                    rich.line_top(byte).map(|top|(base+top-b.top()-px(y)).max(px(0.)))
                } else {None};
                // Keep subpixel deltas across the layout engine's snapping.
                let goal=offset.filter(|d| f32::from(*d-old.offset_in_item).abs()>0.51)
                    .unwrap_or(old.offset_in_item);
                if goal==base {Ok(layout)} else {Err(goal)}
            });
            result.unwrap_or_else(|offset_in_item|{
                list.scroll_to(ListOffset{item_ix:old.item_ix,offset_in_item});
                self.1.prepaint(id,ins,b,state,w,cx)
            })
        } else {self.1.prepaint(id,ins,b,state,w,cx)};
        self.0.update(cx,|p,cx|p.record_position(b,cx));
        layout
    }
    fn paint(&mut self,id:Option<&GlobalElementId>,ins:Option<&InspectorElementId>,b:Bounds<Pixels>,state:&mut (),p:&mut ListPrepaintState,w:&mut Window,cx:&mut App) {
        self.1.paint(id,ins,b,state,p,w,cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{Mark,json};
    #[test]
    fn remember_fractional_offset_and_line() {
        let m=Mark{row:"session:18".into(),offset:78.5,line:Some((4,225,-0.5))};
        assert_eq!(Mark::decode(&m.encode()),Some(m));
        assert!(Mark::decode(&json!(["s:0",-1,null])).is_none());
    }
}
