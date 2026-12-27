//! 聊天页：配对、聊天记录、输入框、确认面板、会话列表。
use crate::{past, side::{Deck, Find}, cards, day, input::{Changed, Enter, Input, Sent}, md::{self, Block, CARDS, wide}, rich::{Rich, Tone}, store::{Did, FileInfo, Item, Pic, Reply, Store}, tex, theme::{Theme, theme}, tray::{self, Tray}, ui::{self, Icon, icon}, work::Work};
use gpui::{prelude::*, *};
unsafe extern "C" { fn kimi_memory_pressure() -> u32; }
use std::{collections::{HashMap, HashSet}, hash::{Hash, Hasher}, sync::Arc, time::{Duration, Instant}};

actions!(app, [PageUp, PageDown, NewTalk, Talks, Escape, NextBox, CloseTab, Side, Search, Commands, ComposeTools, Immerse]);
const WIDE: f32 = 740.;
pub const LEFT: f32 = 232.;

pub enum View { Text(Entity<Rich>), Mark(String, usize, Entity<Rich>), Quote(Entity<Rich>), Code(Entity<Rich>), Table(Vec<Vec<Entity<Rich>>>, Vec<f32>), Rule, Card(cards::View) }
pub struct Part { pub b: Block, view: View, key: String }
pub enum Body { Cold(i64), Older, Mine(Entity<Rich>, Vec<FileInfo>), Hers(Vec<Part>, Arc<String>, Option<crate::store::Peer>), Steps(Vec<String>, bool), Note(String), Task(String), Files(Vec<FileInfo>), Wait(String, Entity<Rich>), Think }
pub struct Row { pub key: String, pub hash: u64, pub at: f64, pub body: Body }
/// 哪个小菜单开着
#[derive(Clone, Copy, PartialEq)]
pub enum Menu { More, Model }
const MODELS: [(&str, &str, &str, &str); 3] = [("neon", "Neon", "Neon Medium", "平时聊天用"), ("helium", "Helium", "Helium Medium", "后台和整理记忆也用它"), ("auto", "自动", "自动", "按问题自己挑")];

#[path="polish.rs"] mod polish;
#[path="composer.rs"] mod composer;
#[path="reading.rs"] mod reading;
#[path="aside.rs"] mod aside;
pub struct Page {
    ux: polish::Experience,
    reading: reading::Reading,
    hovered: Option<String>,
    aside: aside::Aside,
    pub owner: crate::Agent,
    pub home_scroll: ScrollHandle,
    near: std::rc::Rc<std::cell::Cell<Option<std::ops::Range<usize>>>>,
    bound: Vec<Subscription>,
    resume: Option<FocusHandle>,
    pub speech: Option<crate::overview::Speech>,
    pub jobs_open: bool, pub sound_drag:bool, pub settings:bool, pub today:bool, pub home_all:bool, pub menu:Option<Menu>, pub portrait:Arc<Image>,
    pub coach: crate::coach::Coach,
    pub work: Work, pub tray: Tray, pub store: Entity<Store>, pub input: Entity<Input>, host: Entity<Input>, code: Entity<Input>, rows: Vec<Row>, list: ListState, open: HashSet<String>, pub month: Option<(i64, i64)>, pub find: Find, pub deck: Deck, pub sure: Option<past::Spot>, beat: u64, pub talks: bool, focus: FocusHandle,
    faces: HashMap<&'static str, Arc<Image>>, ask: Arc<Image>, born: Option<(String, Instant)>, tick: usize, conv: Option<String>, _subs: Vec<Subscription>,
}
impl Page {
    pub fn preferences_tab(&self)->usize{self.ux.preferences}
    pub fn set_preferences_tab(&mut self,i:usize){self.ux.preferences=i}
    pub fn is_blank(&self) -> bool { self.rows.is_empty() } }
fn hint(owner: crate::Agent) -> &'static str { if owner.claude() { "跟 Claude 说点什么" } else { "跟基米奈说点什么" } }
fn png(b: &[u8]) -> Arc<Image> { Arc::new(Image::from_bytes(ImageFormat::Png, b.to_vec())) }
fn hash(x: impl Hash) -> u64 { let mut h = std::collections::hash_map::DefaultHasher::new(); x.hash(&mut h); h.finish() }

/// 一条回答拆成一块一块；没变的那几块接着用，卡片拖到哪、字选到哪都还在
pub fn parts(owner: crate::Agent, src: &str, conv: &Option<String>, id: i64, old: Vec<Part>, cx: &mut Context<Page>) -> Vec<Part> {
    layout_parts(owner, src,conv,id,old,false,cx)
}
pub fn layout_parts(owner: crate::Agent, src:&str,conv:&Option<String>,id:i64,old:Vec<Part>,reading:bool,cx:&mut Context<Page>)->Vec<Part>{
    let mut old: Vec<Option<Part>> = old.into_iter().map(Some).collect();
    let mut count: HashMap<&str, usize> = HashMap::new();
    let rich = |s: &str, e: f32, f: fn(Rich) -> Rich, cx: &mut Context<Page>| cx.new(|cx| f(Rich::new(s, e, true, cx)));
    let mut blocks = md::blocks(src);
    if !reading && id != i64::MAX { crate::inline::enhance(&mut blocks); }
    blocks.into_iter().enumerate().map(|(i, b)| {
        let n = if CARDS.contains(&b.kind) { let c = count.entry(b.kind).or_default(); *c += 1; *c - 1 } else { 0 };
        if let Some(p) = old.get_mut(i).and_then(|p| p.take_if(|p| p.b == b)) { return p; }
        if matches!(b.kind,"p"|"code") && let Some(slot)=old.get_mut(i)
            && let Some(mut p)=slot.take_if(|p|p.b.kind==b.kind && b.text.starts_with(&p.b.text))
            && let View::Text(r)|View::Code(r)=&p.view {
            r.update(cx,|r,cx| {r.extend_text(&b.text,b.kind=="p");cx.notify()});
            p.b=b;
            return p
        }
        let view = match b.kind {
            "p" => View::Text(rich(&b.text, 15., |r| r, cx)),
            "h" => View::Text(rich(&b.text, if b.level < 3 { 17. } else { 16. }, Rich::bold, cx)),
            "li" => View::Mark(b.mark.clone(), b.level, rich(&b.text, 15., |r| r, cx)),
            "quote" => View::Quote(rich(&b.text, 14.5, |r| r.tone(Tone::Soft), cx)),
            "math" => View::Text({ let r = rich("", 15., |r| r, cx); if let Some(m) = tex::tex(&b.text) { r.update(cx, |r, _| r.set_tree(&m, format!("$${}$$", b.text), true)) } r }),
            "code" => View::Code(cx.new(|cx| Rich::new(&b.text, 13., false, cx).mono())),
            "hr" => View::Rule,
            "table" => {
                let cols = b.rows.iter().map(Vec::len).max().unwrap_or(1);
                let w = (0..cols).map(|c| (b.rows.iter().map(|r| r.get(c).map_or(0., |s| wide(s))).fold(0., f32::max) * 14.5 + 26.).clamp(52., 260.)).collect();
                View::Table(b.rows.iter().enumerate().map(|(k, r)| (0..cols).map(|c| rich(r.get(c).map_or("", String::as_str), 14., if k == 0 && b.rows.len() > 1 { Rich::bold } else { |r| r }, cx)).collect()).collect(), w)
            }
            _ => View::Card(cards::make(b.clone(), Reply::new(owner, conv, id, b.kind, n), cx)),
        };
        Part { key: if matches!(view, View::Card(_)) { format!("{}:{id}:{}:{n}", conv.as_deref().unwrap_or(""), b.kind) } else { String::new() }, b, view }
    }).collect()
}

/// 一块里能选的文字，按读的顺序；前面那个是复制时和上一段之间放什么
pub fn part_texts(p: &Part) -> Vec<(&'static str, Entity<Rich>)> {
    match &p.view {
        View::Text(r) | View::Mark(_, _, r) | View::Quote(r) | View::Code(r) => vec![("\n", r.clone())],
        View::Table(l, _) => l.iter().flat_map(|r| r.iter().enumerate().map(|(k, c)| (if k == 0 { "\n" } else { " | " }, c.clone()))).collect(),
        _ => vec![],
    }
}
pub fn texts(r: &Row) -> Vec<(&'static str, Entity<Rich>)> { match &r.body { Body::Mine(r, _) => vec![("\n", r.clone())], Body::Hers(l, ..) => l.iter().flat_map(part_texts).collect(), _ => vec![] } }
pub fn sign(i: &Item, now: bool) -> u64 { hash((&i.role, &i.model, &i.peer, &i.text, &i.steps, i.files.iter().map(|f| (&f.path, f.size, f.mtime)).collect::<Vec<_>>(), now)) }
/// 一条内容变成一行；now：她正在做这几步
pub fn make(owner: crate::Agent, i: Item, now: bool, conv: &Option<String>, was: Option<Body>, cx: &mut Context<Page>) -> Body {
    match i.role.as_str() {
        "me" => Body::Mine(cx.new(|cx| Rich::new(&i.text, 15., false, cx)), i.files),
        "steps" => Body::Steps(i.steps, now), "note" => Body::Note(i.text), "task" => Body::Task(i.text), "files" => Body::Files(i.files),
        _ => Body::Hers(parts(owner, &i.text, conv, i.id, if let Some(Body::Hers(p, ..)) = was { p } else { vec![] }, cx), Arc::new(i.text), i.peer),
    }
}
impl Page {
    pub fn new(owner: crate::Agent, cx: &mut Context<Self>) -> Self {
        let store = owner.store(cx);
        let input = cx.new(|cx| Input::new(hint(owner), hint(owner), Enter::Send, cx));
        let host = cx.new(|cx| Input::new("100.x.x.x", "服务地址", Enter::Next, cx));
        let code = cx.new(|cx| Input::new("8 位字母和数字", "配对码", Enter::Next, cx));
        let list = ListState::new(0, ListAlignment::Bottom, px(400.));
        list.set_follow_mode(FollowMode::Tail);
        // Keep the scroll callback O(1). Coalesce input until the list has
        // been laid out and the visible text has had its share of the frame.
        let near = std::rc::Rc::new(std::cell::Cell::new(None));
        let range = near.clone();
        list.set_scroll_handler(move |ev, _, _| range.set(Some(ev.visible_range.clone())));
        let query=cx.new(|cx|Input::new("搜索命令或快捷键…","命令面板",Enter::Next,cx));
        let question=cx.new(|cx|Input::new("接着问这里…","局部追问",Enter::Next,cx));
        let subs = vec![
            cx.subscribe(&question, |p:&mut Self,_,e:&Sent,cx|p.ask_aside(&e.0,cx)),
            cx.subscribe(&query,|p,_,_:&Changed,cx|{p.ux.index=0;p.ux.results.scroll_to_top_of_item(0);cx.notify()}),
            cx.observe(&store, |p: &mut Self, _, cx| p.refresh(cx)),
            cx.subscribe(&input, |p, _, e: &Sent, cx| p.say(&e.0, cx)),
            cx.subscribe(&input, |p, _, _: &Changed, cx| { p.checkpoint_draft(cx); if p.input.read(cx).e.text.is_empty() && !p.tray.any(){ p.ux.tools=Default::default() } cx.notify() }),
            cx.subscribe(&code, |p, _, _: &Sent, cx| p.pair(cx)),
            cx.subscribe(&store, |p, _, e: &Did, cx| match e {
                Did::StudyScroll(_) | Did::StudyAside(_) => (),
                Did::Type(t) => { p.leave_reading(); p.input.update(cx, |i, cx| { let old = i.e.text.trim_end().to_string(); i.set(&if old.is_empty() { t.clone() } else { format!("{old}\n{t}") }, cx) }); p.resume=Some(p.input.focus_handle(cx)); cx.notify() }
                Did::Back(t, f) => tray::back(p, t, f, cx),
                Did::Delegated(text) => p.input.update(cx, |i, cx| { if i.e.text.as_str() == text.as_str() { i.set("", cx); } }),
                Did::Sent => { p.ux.tools=Default::default(); p.today=false; p.list.set_follow_mode(FollowMode::Tail); p.list.scroll_to_end() }
            }),
        ];
        let mut pressure=unsafe { kimi_memory_pressure() };
        cx.spawn(async move |me, cx| {
            let mut delay=1000;
            loop {
                cx.background_executor().timer(Duration::from_millis(delay)).await;
                let Ok(next)=me.update(cx, |p:&mut Page,cx| {
                    let current=unsafe { kimi_memory_pressure() };
                    if current!=pressure { pressure=current;p.release_caches(cx); }
                    if let Some(v)=&mut p.speech && !matches!(v.child.try_wait(),Ok(None)) {p.speech=None;cx.notify()}
                    let s=p.store.read(cx);
                    let animate=!p.bound.is_empty() && !p.today && s.status=="working" && p.motion(cx);
                    if animate {p.tick+=1;cx.notify()}
                    if animate || p.speech.is_some() {350} else {1500}
                }) else {break};
                delay=next;
            }
        }).detach();
        cx.spawn(async move |me, cx| loop {
            cx.background_executor().timer(Duration::from_secs(300)).await;
            if me.update(cx, |p: &mut Page, cx| if p.store.read(cx).online { p.store.update(cx, |s, cx| s.refresh_side(cx)) }).is_err() { return; }
        }).detach();
        let find = Find::new(cx);
        Self::watch_activity(cx);
        let mut me = Page { owner, ux:polish::Experience::new(query), hovered:None, aside:aside::Aside::new(question), reading:Default::default(), near, home_scroll:Default::default(), resume:None, bound:vec![], speech:None,today:!owner.claude() && !std::env::args_os().any(|x|x=="--chat"), home_all:false, menu:None, sound_drag:false, settings:false,
            portrait:if owner.claude() {png(include_bytes!("../assets/public-claude-back.png"))} else {png(include_bytes!("../assets/public-back.png"))}, work: Work::default(), tray: Tray::default(), faces: if owner.claude() {
                [("busy",png(include_bytes!("../assets/public-claude-busy.png"))),
                 ("working",png(include_bytes!("../assets/public-claude-working.png"))),
                 ("idle",png(include_bytes!("../assets/public-claude-idle.png"))),
                 ("sleeping",png(include_bytes!("../assets/public-claude-sleeping.png"))),
                 ("done",png(include_bytes!("../assets/public-claude-done.png"))),
                 ("received",png(include_bytes!("../assets/public-claude-received.png")))].into_iter().collect()
            } else { [("busy", &include_bytes!("../assets/public-busy.png")[..]), ("done", include_bytes!("../assets/public-done.png")), ("idle", include_bytes!("../assets/public-idle.png")), ("received", include_bytes!("../assets/public-received.png")), ("sleeping", include_bytes!("../assets/public-sleeping.png")), ("working", include_bytes!("../assets/public-working.png"))].into_iter().map(|(k, b)| (k, png(b))).collect() },
            ask:if owner.claude(){png(include_bytes!("../assets/public-claude-ask.png"))} else {png(include_bytes!("../assets/public-ask.png"))}, store, input, host, code, rows: vec![], list, open: HashSet::new(), month: None, find, deck: Deck::default(), sure: None, beat: 0, talks: false, jobs_open: false, coach: Default::default(), focus: cx.focus_handle(), born: None, tick: 0, conv: None, _subs: subs };
        me.refresh(cx);
        me
    }

    pub fn probe(&self, window: &Window, cx: &App) {
        self.reading_probe();self.ux_probe(cx);
        self.aside.probe();
        if self.tray.pick.is_some() {
            eprintln!("selection {} {}",f32::from(self.tray.pill.left()),f32::from(self.tray.pill.top()));
        }
        crate::strips::probe(cx);
        let pos = self.list.logical_scroll_top();
        eprintln!("page {:?} {:?} top {}+{} draft {} files {} focus {} rows {}",
            self.owner, window.window_handle().window_id(), pos.item_ix, f32::from(pos.offset_in_item),
            self.input.read(cx).e.text.len(), self.tray.any(), self.input.focus_handle(cx).is_focused(window), self.rows.len());
    }
    // Only focus, pointer location and appearance belong to a specific window.
    // The page keeps receiving replies and upload events even while off-screen.
    pub fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.bound = self.find.bind(window, cx);
        self.bound.push(cx.observe_window_activation(window,|p,win,cx|{
            if !win.is_window_active(){p.ux.drag=None;p.ux.context=None}
            cx.notify()
        }));
        self.bound.push(cx.subscribe_in(&self.ux.query,window,|p,_,_:&Sent,w,cx|p.execute_selected(w,cx)));
        self.bound.push(cx.subscribe_in(&self.host, window, |p, _, _: &Sent, w, cx| {
            w.focus(&p.code.focus_handle(cx), cx)
        }));
        self.bound.push(cx.subscribe_in(&self.store, window, |p, _, e: &Did, window, cx| {
                if let Did::StudyAside(quote) = e {
                    p.picked(quote, "矩阵".into(), window.mouse_position(), cx);
                    p.open_aside(window, cx);
                } else if let Did::StudyScroll(delta) = e {
                    let pane = p.work.tabs.get(p.work.at).and_then(|tab| match &tab.kind {
                        crate::work::Kind::Past(past) => Some(&past.list),
                        crate::work::Kind::Doc(_, list) => Some(list),
                        _ => None,
                    });
                    let active = pane.filter(|list| p.work.open() && list.viewport_bounds().contains(&window.mouse_position()));
                    if let Some(list) = active {
                        list.scroll_by(px(*delta));
                    } else {
                        p.scroll_chat(px(*delta));
                    }
                    cx.notify();
                }
        }));
        self.bound.push(cx.observe_window_appearance(window, |_, _, cx| cx.notify()));
        let focus = self.resume.take().unwrap_or_else(|| self.input.focus_handle(cx));
        window.focus(&focus, cx);
        self.restore_focus(window, cx);
        cx.notify();
    }
    pub fn detach(&mut self, window: Option<&Window>, cx: &mut Context<Self>) {
        self.sound_drag=false;self.ux.drag=None;self.ux.context=None;
        self.bound.clear();
        if self.resume.is_none() { self.resume = window.and_then(|w| w.focused(cx)); }
        self.work.dragging = false;
    }

    // Keep one editable agenda across chat and the reading tab.
    pub fn reading_parts(&self,row:&str,source:&str,conv:&str,id:i64,cx:&mut Context<Self>)->Vec<Part>{
        let mut parts=layout_parts(self.owner, source,&Some(conv.into()),id,vec![],true,cx);
        if let Some(Body::Hers(original,..))=self.rows.iter().find(|r|r.key==row).map(|r|&r.body) {
            for p in &mut parts {
                if p.b.kind!="日程" {continue}
                if let Some(View::Card(v))=original.iter().find(|q|q.key==p.key && q.b==p.b).map(|q|&q.view) {
                    p.view=View::Card(v.clone());
                }
            }
        }
        parts
    }
    fn say(&mut self, t: &str, cx: &mut Context<Self>) {
        let (online, wait, moving) = { let s = self.store.read(cx); (s.online && s.paired() && s.loaded, s.approval.is_some(), s.moving) };
        if !online || wait || moving { // 发不出去就把字留在输入框里
            self.input.update(cx, |i, cx| i.set(t, cx));
            return self.store.update(cx, |s, cx| s.tell(if moving { "正在换一段，等一下再发" } else if wait { "她在等你确认，先决定要不要做" } else { "连不上服务端，这句先留着" }, cx));
        }
        match self.pack(t) {
            Ok((t, files)) => self.store.update(cx, |s, cx| s.send_with(&t, files, cx)),
            Err(w) => { self.input.update(cx, |i, cx| i.set(t, cx)); self.store.update(cx, |s, cx| s.tell(w, cx)) }
        }
        cx.notify()
    }
    fn pair(&mut self, cx: &mut Context<Self>) { let (h, c) = (self.host.read(cx).e.text.clone(), self.code.read(cx).e.text.clone()); self.store.update(cx, |s, cx| s.pair(&h, &c, cx)) }

    /// 状态变了：算出该有哪几行，只换有变化的那一段，别的位置不动
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let me = self.store.clone();
        let s = me.read(cx);
        if (self.conv.is_none() && s.busy()) || !s.pending.is_empty() {self.today=false;}
        let switching=s.conv!=self.conv;
        if switching { self.ux.reset(); if self.conv.is_some() {self.resume=Some(self.input.focus_handle(cx))} self.aside.clear(cx); self.tray.pick=None; self.change_conversation(cx); self.speech=None; self.coach.clear(); self.jobs_open = false; self.conv = me.read(cx).conv.clone(); self.open.clear(); }
        let s=me.read(cx);
        let (working, blocked) = (s.status == "working", s.status == "blocked");
        let last_me = s.items.iter().rposition(|i| i.role == "me");
        let conv = s.conv.clone();
        enum New { Older, Day(String), Item(usize, bool), Wait(String, String), Think }
        let mut want: Vec<(String, u64, New)> = vec![];
        if s.older { want.push(("older".into(), 0, New::Older)) }
        let split = past::split_days(&s.items, day::local(day::now()).0);
        for (k, i) in s.items.iter().enumerate() {
            if let Some(d) = split.get(&i.id) { want.push((format!("{}:d{}", conv.as_deref().unwrap_or(""), i.id), hash(d), New::Day(d.clone()))) }
            let now = i.role == "steps" && (working || blocked) && k + 1 == s.items.len() && last_me.is_none_or(|m| k > m);
            want.push((format!("{}:{}", conv.as_deref().unwrap_or(""), i.id), if now {sign(i,true)} else {i.signature}, New::Item(k, now)));
        }
        for p in &s.pending { want.push((p.id.clone(), 0, New::Wait(p.id.clone(), p.text.clone()))) }
        if working && (s.items.last().is_none_or(|i| i.role != "steps") || !s.pending.is_empty()) { want.push(("think".into(), 0, New::Think)) }

        let (ask, beat) = (s.current_ask().map(|a| a.id.clone()), s.beat);

        let same = |a: &Row, b: &(String, u64, New)| a.key == b.0 && a.hash == b.1;
        let head = self.rows.iter().zip(&want).take_while(|(a, b)| same(a, b)).count();
        let most = self.rows.len().min(want.len()) - head;
        let tail = self.rows.iter().rev().zip(want.iter().rev()).take(most).take_while(|(a, b)| same(a, b)).count();
        let (old, new) = (head..self.rows.len() - tail, want.len() - head - tail);
        let changed = !old.is_empty() || new > 0;
        if changed {
            let inplace = old.len()==new && self.rows[old.clone()].iter().zip(&want[head..head+new])
                .all(|(a,b)| a.key==b.0);
            if !switching && old.contains(&self.list.logical_scroll_top().item_ix) { self.reflow() }
            let end = self.rows.split_off(old.end);
            let mut gone: HashMap<String, Body> = self.rows.split_off(head).into_iter().map(|r| (r.key, r.body)).collect();
            for (key, hash, n) in want.into_iter().skip(head).take(new) {
                let was = gone.remove(&key);
                let at = if let New::Item(i, _) = &n { me.read(cx).items[*i].at } else { 0. };
                let body = match n {
                    New::Older => Body::Older, New::Day(d) => Body::Note(d), New::Think => Body::Think,
                    New::Wait(id, t) => Body::Wait(id, cx.new(|cx| Rich::new(&t, 15., false, cx))),
                    New::Item(i, now) => {
                        let item=&me.read(cx).items[i];
                        if matches!(was,None|Some(Body::Cold(_))) && i+16<me.read(cx).items.len()
                            && matches!(item.role.as_str(),"her"|"me") {
                            Body::Cold(item.id)
                        } else {
                            make(self.owner, item.clone(), now, &conv, was, cx)
                        }
                    }
                };
                self.rows.push(Row { key, hash, at, body });
            }
            self.rows.extend(end);
            if inplace {
                self.list.remeasure_items(old);
            } else {
                self.list.splice(old, new);
            }
            // 她接着写时卡片会重做，右边开着的换成新的那张
            for t in self.rows[head..head + new].iter().filter_map(|r| if let Body::Hers(l, ..) = &r.body { Some(l) } else { None }).flatten() { if let View::Card(v) = &t.view { self.work.renew(&t.key, v, cx) } }
        }
        self.align_history(changed,cx);

        if beat != self.beat { self.beat = beat; self.renew_past(cx) }
        if ask != self.born.as_ref().map(|b| b.0.clone()) {
            self.born = ask.map(|a| (a, Instant::now()));
            if self.born.is_some() {
                self.talks = false; self.resume = Some(self.focus.clone());
                cx.spawn(async move |me, cx| { cx.background_executor().timer(Duration::from_millis(720)).await; me.update(cx, |_, cx| cx.notify()).ok(); }).detach();
            } else { self.resume = Some(self.input.focus_handle(cx)) }
        }
        cx.notify()
    }
    fn restore_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = self.resume.take() { window.focus(&focus, cx) }
        let locked = !self.store.read(cx).paired();
        let on = |p: &Entity<Input>, window: &Window, cx: &App| p.focus_handle(cx).is_focused(window);
        if locked && !on(&self.host, window, cx) && !on(&self.code, window, cx) { window.focus(&self.host.focus_handle(cx), cx) }
        else if !locked && (on(&self.host, window, cx) || on(&self.code, window, cx)) { self.code.update(cx, |c, cx| c.set("", cx)); window.focus(&self.input.focus_handle(cx), cx) }
    }

    fn file(&self, k: usize, f: &FileInfo, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let s = self.store.read(cx);
        let g = f.clone();
        let open = cx.listener(move |p: &mut Self, _: &ClickEvent, _, cx| p.show_file(&g, cx));
        if f.image && f.size.is_some() {
            match s.pics.get(&format!("{}|{}", f.path, f.mtime)) {
                Some(Pic::Got(i)) => {
                    let i = i.clone();
                    // 按图片本来的比例定大小，最长的一边 320
                    let (w, h) = i.clone().use_render_image(window, cx).map_or((320., 200.), |r| { let s = r.size(0); (i32::from(s.width).max(1) as f32, i32::from(s.height).max(1) as f32) });
                    let k2 = (320. / w.max(h)).min(1.);
                    return div().id(k).role(Role::Button).aria_label(format!("打开 {}", f.name)).cursor_pointer().on_click(open).child(img(i).w(px(w * k2)).h(px(h * k2)).rounded(px(16.))).into_any_element();
                }
                None => {
                    let (store,image)=(self.store.clone(),f.clone());
                    cx.defer(move |cx|store.update(cx,|s,cx|s.picture(&image,cx)));
                    return div().w(px(200.)).h(px(140.)).rounded(px(16.)).bg(t.card).into_any_element()
                }
                Some(Pic::Wait) => return div().w(px(200.)).h(px(140.)).rounded(px(16.)).bg(t.card).flex().items_center().justify_center().text_color(t.soft).text_size(px(13.)).child("正在取图片…").into_any_element(),
                _ => {}
            }
        }
        let busy = s.busy_file.contains(&f.path);
        let n = f.size.map_or("文件已不在".into(), |n| if n < 1024 { format!("{n} B") } else if n < 1 << 20 { format!("{} KB", n / 1024) } else { format!("{:.1} MB", n as f64 / 1048576.) });
        div().id(k).role(Role::Button).aria_label(format!("打开 {}", f.name)).w(px(340.)).max_w_full().px(px(14.)).py(px(11.)).rounded(px(16.)).bg(t.card).border_1().border_color(t.line).flex().items_center().gap(px(12.))
            .when(f.size.is_some(), |d| d.cursor_pointer().hover(move |s| s.border_color(t.accent)).on_click(open))
            .child(div().flex_none().size(px(38.)).rounded(px(11.)).bg(t.mine).flex().items_center().justify_center().child(icon(Icon::Page, 20., t.accent)))
            .child(div().flex_1().min_w_0().flex().flex_col().child(div().truncate().child(f.name.clone())).child(div().text_size(px(12.5)).text_color(t.soft).child(if busy { "正在取…".into() } else { n }))).into_any_element()
    }
    pub fn part(&self, k: usize, p: &Part, work: bool, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        match &p.view {
            View::Text(r) => div().w_full().when(p.b.kind == "h", |d| d.pt(px(if k>0 {10.}else{3.}))).when(p.b.kind=="math",|d|d.py(px(5.))).child(r.clone()).into_any_element(),
            View::Mark(m, level, r) => div().w_full().pl(px(*level as f32 * 20.)).flex().child(div().flex_none().min_w(px(if m.chars().count() == 1 { 18. } else { 25. })).pt(px(1.5)).line_height(px(24.)).text_color(t.soft).child(m.clone())).child(div().flex_1().min_w_0().child(r.clone())).into_any_element(),
            View::Quote(r) => div().w_full().pl(px(14.)).border_l_2().border_color(t.edge).child(r.clone()).into_any_element(),
            View::Code(r) => div().id(("code-area",k)).w_full().when(work, |d|d.max_h(px(390.)).overflow_y_scroll()).px(px(14.)).py(px(9.)).rounded(px(12.)).bg(t.card).border_1().border_color(t.line).child(r.clone()).into_any_element(),
            View::Rule => div().py(px(6.)).child(ui::rule(cx)).into_any_element(),
            View::Card(v) => {
                if !work && !self.ux.immerse && p.b.kind=="日程" && self.work.open() && self.work.tabs.get(self.work.at).is_some_and(|tab|
                    matches!(&tab.kind,crate::work::Kind::Doc(parts,_) if parts.iter().any(|b|b.key==p.key && b.b==p.b))) {
                    return ui::word(("inline-agenda",k),"日程正在右侧编辑 · 回到这里",t.accent)
                        .on_click(cx.listener(|p,_,_,cx|{p.work.hidden=true;cx.notify()})).into_any_element()
                }
                if work || !["函数", "草稿", "流程", "图表", "资料卡"].contains(&p.b.kind) { return div().w_full().py(px(3.)).child(v.any()).into_any_element(); }
                let (v2, key) = (v.clone(), p.key.clone());
                let name = Some(p.b.text.clone()).filter(|t| !t.is_empty()).unwrap_or(p.b.kind.to_string());
                let there = self.work.has(&p.key);
                let n2 = name.clone();
                let open = cx.listener(move |p: &mut Self, _: &ClickEvent, _, cx| p.show_card(&key, &n2, &v2, cx));
                if there { let note = if self.work.hidden { "点开看" } else { "已在右边打开" }; return div().w_full().py(px(3.)).child(ui::sheet(cx).id(k).role(Role::Button).aria_label(format!("{name}，{note}")).px(px(16.)).py(px(11.)).flex().items_center().gap(px(10.)).cursor_pointer().hover(move |s| s.border_color(t.accent)).on_click(open).child(icon(Icon::Side, 18., t.accent)).child(div().flex_1().min_w_0().truncate().child(name)).child(div().text_size(px(13.)).text_color(t.soft).child(note))).into_any_element(); }
                div().w_full().py(px(3.)).flex().gap(px(4.)).child(div().flex_initial().min_w_0().w_full().max_w(px(if p.b.kind == "资料卡" { WIDE } else if ["函数", "草稿"].contains(&p.b.kind) { 640. } else { 560. })).child(v.any()))
                    .child(div().id(k).role(Role::Button).aria_label(format!("把{name}放到右边")).flex_none().size(px(32.)).rounded(px(9.)).flex().items_center().justify_center().cursor_pointer().hover(move |s| s.bg(t.tint())).on_click(open).child(icon(Icon::Side, 17., t.soft))).into_any_element()
            }
            View::Table(rows, want) => {
                let room = ui::inner(work) - 2.;
                let sum: f32 = want.iter().sum();
                let g = (room / sum).clamp(1., 1.6);
                let many = rows.len() > 1;
                div().w_full().flex().child(div().id(k).max_w_full().rounded(px(12.)).border_1().border_color(t.line).overflow_x_scroll().restrict_scroll_to_axis()
                    .child(div().w(px(sum * g)).flex().flex_col().children(rows.iter().enumerate().map(|(i, r)| div().w_full().flex().when(i > 0, |d| d.border_t_1().border_color(t.line)).when(i == 0 && many, |d| d.bg(t.card))
                        .children(r.iter().zip(want).map(|(c, w)| div().flex_none().w(px(w * g)).px(px(11.)).py(px(6.)).child(c.clone()))))))).into_any_element()
            }
        }
    }
    pub fn release_caches(&self,cx:&mut App) {
        crate::strips::release(cx);
        let frame=crate::rich::frame();
        for row in &self.rows {
            for (_,entity) in texts(row) {
                let r=entity.read(cx);
                if (self.bound.is_empty() || r.seen+2<frame) && !r.picking { r.discard_layout(); }
            }
        }
        self.store.update(cx,|s,_|s.pics.retain(|_,p|matches!(p,Pic::Wait)));
    }
    pub fn list_contains(&self,a:&Entity<Rich>,cx:&App) -> bool {
        let r=a.read(cx);
        !self.today && r.bounds.intersects(&self.list.viewport_bounds())
            && self.rows.iter().rev().any(|row|match &row.body {
                Body::Mine(t,_)=>t==a,
                Body::Hers(l,..)=>l.iter().any(|p| part_texts(p).iter().any(|(_,t)| t==a)),
                _=>false
            })
    }
    fn prepare_neighbors(&self, window: &mut Window, cx: &App) {
        let Some(range) = self.near.take() else { return };
        for step in 0..3 {
            for (ix, above) in [(range.start.checked_sub(step + 1), true), (Some(range.end + step), false)] {
                let Some(row) = ix.and_then(|i| self.rows.get(i)) else { continue };
                let text = match &row.body {
                    Body::Mine(r, _) => Some(r),
                    Body::Hers(parts, ..) => {
                        let edge = if above { parts.last() } else { parts.first() };
                        match edge.map(|p| &p.view) {
                            Some(View::Text(r) | View::Quote(r) | View::Mark(_, _, r) | View::Code(r)) => Some(r),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(r) = text { r.read(cx).prepare_edge(above, window, cx) }
            }
        }
    }
    fn load_row(&mut self, i:usize, cx:&mut Context<Self>) {
        if let Some(Body::Cold(id))=self.rows.get(i).map(|r|&r.body) {
            let items=&self.store.read(cx).items;
            if let Some(item)=items.binary_search_by_key(id, |item|item.id).ok().and_then(|i|items.get(i))
                .or_else(||items.iter().find(|item|item.id==*id)) {
                self.rows[i].body=make(self.owner,item.clone(),false,&self.conv,None,cx);
            }
        }
    }
    fn row(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.load_row(i,cx);
        let Some(r) = self.rows.get(i) else { return div().into_any_element() };
        let star = if matches!(r.body, Body::Mine(..) | Body::Hers(..) | Body::Files(_)) { r.key.rsplit_once(':').and_then(|(c, n)| Some((c.to_string(), n.parse().ok()?))).and_then(|x| self.star(x, false, if matches!(r.body, Body::Mine(..)) { 8. } else { 0. }, cx)) } else { None };
        let msg = r.key.rsplit_once(':').and_then(|(_,n)| n.parse::<i64>().ok()).filter(|_| matches!(r.body,Body::Mine(..)|Body::Hers(..)));
        let hover_id=r.key.clone();
        div().id(SharedString::from(r.key.clone()))
            .when(msg.is_some(), |d|d.on_hover(cx.listener(move |p,on:&bool,_,cx| {
                if *on && p.hovered.as_ref()!=Some(&hover_id) {p.hovered=Some(hover_id.clone())}
                else if !*on && p.hovered.as_ref()==Some(&hover_id) {p.hovered=None}
                else {return}
                cx.notify()
            }))).when_some(msg,|d,id| d.on_mouse_down(MouseButton::Right,cx.listener(move |p,ev:&MouseDownEvent,_,cx| {p.ux.context=Some((id,ev.position));cx.notify()}))).group("line").w_full().px(px(24.)).pt(px(if i == 0 { 22. } else { 0. })).pb(px(16.)).child(div().relative().w_full().max_w(px(WIDE)).mx_auto().child(self.look(r, false, window, cx)).children(star)).into_any_element()
    }
    /// 一行的样子；work：在右边的工作区里
    pub fn look(&self, r: &Row, work: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let bubble = |r: &Entity<Rich>| div().max_w(relative(0.82)).px(px(16.)).py(px(8.)).rounded(px(18.)).bg(t.mine).child(r.clone());
        let mine = || div().w_full().flex().flex_col().items_end().gap(px(6.));
        // 几点发的，鼠标放上来才显示
        let clock = (r.at > 0.).then(|| div().flex_none().text_size(px(12.)).text_color(t.soft).opacity(0.).group_hover("line", |s| s.opacity(1.)).child(day::clock(day::local(r.at).1)));
        match &r.body {
            Body::Cold(_) => div().into_any_element(),
            Body::Older => { let l = self.store.read(cx).loading; div().w_full().flex().justify_center().child(ui::word("older", if l { "正在取…" } else { "看更早的" }, t.accent).on_click(cx.listener(|p, _, _, cx| p.store.update(cx, |s, cx| s.more(cx))))).into_any_element() }
            Body::Mine(r, f) => mine().children(f.iter().enumerate().map(|(k, f)| self.file(k, f, window, cx))).child(div().w_full().flex().justify_end().items_center().gap(px(9.)).children(clock).child(bubble(r))).into_any_element(),
            Body::Wait(id, r) => {
                let (a, b) = (id.clone(), id.clone());
                let p = self.store.read(cx).pending.iter().find(|p| p.id == *id);
                let (sent, error) = p.map_or((true, None), |p| (p.sent, p.error.clone()));
                let files = p.map_or(vec![], |p| p.files.iter().map(|f| f.0.clone()).collect::<Vec<_>>());
                mine().children(files.into_iter().map(|f| div().max_w(relative(0.82)).px(px(12.)).py(px(6.)).rounded(px(12.)).bg(t.card).border_1().border_color(t.line).flex().items_center().gap(px(8.)).text_size(px(13.5)).child(icon(Icon::Page, 16., t.accent)).child(div().min_w_0().truncate().child(f)))).child(bubble(r)).child(match error {
                    Some(e) => div().flex().items_center().text_size(px(13.)).text_color(t.red).child(e)
                        .child(ui::word("again", "重试", t.accent).on_click(cx.listener(move |p, _, _, cx| p.store.update(cx, |s, cx| s.deliver(a.clone(), cx)))))
                        .child(ui::word("back", "撤回", t.accent).on_click(cx.listener(move |p, _, _, cx| p.store.update(cx, |s, cx| s.take_back(&b, cx))))),
                    None => div().text_size(px(12.5)).text_color(t.soft).child(if sent { "已送到" } else { "正在发送…" }),
                }).into_any_element()
            }
            Body::Hers(l, text, peer) => {
                let text = text.clone();
                let s = self.store.read(cx);
                let latest = s.items.iter().rev().find(|i| matches!(&*i.role, "me" | "her" | "task"))
                    .filter(|i| !work && i.role == "her" && r.key == format!("{}:{}", s.conv.as_deref().unwrap_or(""), i.id));
                let model = latest.and_then(|i| match i.model.as_str() {
                    "gemini-4-neon-medium" => Some("Neon Medium"), "gemini-helium-medium" => Some("Helium Medium"), _ => None
                });
                let review = latest.is_some() && s.status == "idle" && s.pending.is_empty() && !s.moving;
                let study=if l.iter().any(|p|p.b.kind=="日程") {None} else {
                    l.iter().find(|p|p.b.kind=="学习" && matches!(p.b.text.as_str(),"代码"|"读码"))
                        .map(|p|(p.b.text.clone(),p.b.rows[0][0].clone()))
                        .or_else(|| l.iter().any(|p|matches!(p.b.kind,"学习"|"math"|"函数"|"code") ||
                            (p.b.kind=="p" && (p.b.text.contains('$') || p.b.text.contains("矩阵") || p.b.text.contains("求导"))))
                            .then(||("原文".to_string(),String::new())))
                };
                let row=r.key.clone();
                let speech_key=row.clone();
                let copy=text.clone();
                let copied=self.ux.copied.as_ref().is_some_and(|v|v.0==row);
                let copy_key=row.clone();
                let hovered=self.hovered.as_ref()==Some(&row)||copied;
                let reduce=!self.motion(cx);
                let speaking=self.speech.as_ref().is_some_and(|s|s.key==row);
                let voice=text.clone();
                let more=self.open.contains(&format!("more:{row}"));
                let read=text.clone();
                let code=study.as_ref().is_some_and(|x|x.0!="原文") || l.iter().any(|p|p.b.kind=="code");
                let has_study=study.is_some();
                div().w_full().flex().flex_col().gap(px(9.))
                    .when_some(peer.clone(), |d, source| d.child(div().flex().items_center().border_l_2().border_color(t.accent)
                        .child(ui::word("peer", source.label, t.accent).text_size(px(13.)).on_click(cx.listener(move |p, _, _, cx| p.show_peer(&source.id, cx))))))
                    .children(l.iter().enumerate().map(|(k, p)| self.part(k, p, work, cx)))
                    .child(div().flex().items_center().flex_wrap()
                        .when(!work && !more && !speaking && !hovered,|d|d.opacity(if self.ux.immerse{0.}else{0.72}))
                        .when(!work && (!has_study || more || speaking),|d|d.child(ui::word("listen",if speaking {"停止朗读"} else {"朗读"},t.soft)
                            .on_click(cx.listener(move|p,_,_,cx|p.listen(&speech_key,&voice,cx)))))
                        .when_some(study, |d,(kind,body)|{
                            let source=text.clone();
                            let label=match kind.as_str() {"代码"=>"分步执行","读码"=>"逐行读码",_=>"拆开学"};
                            d.child(ui::word("study-here",label,t.accent).on_click(cx.listener(move|p,_,_,cx|{
                                crate::study::open(p.owner, &kind,if body.is_empty(){&source}else{&body},cx)
                            })))
                        })
                        .when_some(r.key.rsplit_once(':').and_then(|(_,n)| n.parse::<i64>().ok()).filter(|_| !work && has_study), |d,id|
                            d.child(ui::word("verify",if code {"检查错误"} else {"独立验算"},t.soft).on_click(cx.listener(move |p,_,_,cx| p.open_coach(if code {"debug"} else {"verify"},id,cx)))))
                        .when(!work,|d|{
                            let key=row.clone();
                            d.child(ui::word("immersive",if self.ux.immerse{"退出阅读"}else{"沉浸阅读"},t.accent).tooltip(ui::tip("沉浸阅读  ⇧⌘F"))
                                .on_click(cx.listener(|p,_,w,cx|p.toggle_reading(w,cx))))
                            .when(more,|d|d.child(ui::word("focus","专注阅读",t.soft).on_click(cx.listener(move|p,_,_,cx|p.read_answer(&key,&read,cx)))))
                        })
                        .child(ui::word("more","···",t.soft).aria_label("更多操作").on_click(cx.listener(move|p,_,_,cx|{
                            let key=format!("more:{row}");
                            if !p.open.remove(&key) {p.open.insert(key);}
                            cx.notify()
                        })))
                        .when_some(r.key.rsplit_once(':').and_then(|(_,n)| n.parse::<i64>().ok()).filter(|_| !work && more), |d,id|
                            d.child(ui::word("recheck","复核与记忆",t.soft).on_click(cx.listener(move |p,_,_,cx| p.open_coach("turn",id,cx)))))
                        .when(more && (!has_study || code),|d|d.child(ui::word("study-all", "拆开学", t.soft).on_click(cx.listener(move |p, _, _, cx| crate::study::open(p.owner, "原文", &text, cx)))))
                        .when(!self.owner.claude() && review && more, |d| d.child(ui::word("review", "再想深一点", t.soft).on_click(cx.listener(|p, _, _, cx| {
                            let has = p.tray.any() || !p.input.read(cx).e.text.trim().is_empty();
                            p.store.update(cx, |s, cx| {
                                if has { return s.tell("输入框里还有内容，先处理完再复核", cx); }
                                s.mode = "neon";
                                cx.emit(Did::Type("请复核上条回答，纠正错误并解释推理。只看已有内容，不重复执行任务。".into())); cx.notify();
                            });
                        }))))
                        .when(!work,|d|d.child(div().flex_none().size(px(34.)).when(hovered,|d| {
                            let button=ui::round("copy-msg",if copied{"已复制"}else{"复制回答"},if copied {Icon::Tick}else{Icon::Page},cx)
                                .on_click(cx.listener(move|p,_,_,cx|{
                                    cx.write_to_clipboard(ClipboardItem::new_string((*copy).clone()));
                                    p.copy_done(copy_key.clone(),cx)
                                }));
                            if reduce {d.child(button)} else {
                                d.child(button.with_animation("hover-copy", Animation::new(Duration::from_millis(125)),
                                    |b,f| b.opacity(f)))
                            }
                        })))
                        .when_some(model, |d, name| d.child(div().pl(px(8.)).text_size(px(12.)).text_color(t.soft).child(name)))
                        .children(clock.map(|c| c.pl(px(8.)))))
                    .into_any_element()
            },
            Body::Files(f) => div().w_full().flex().flex_col().items_start().gap(px(8.)).children(f.iter().enumerate().map(|(k, f)| {
                let save=f.clone();
                div().id(("file",k)).flex().flex_wrap().items_center().child(self.file(k,f,window,cx))
                    .when(f.size.is_some(), |d|d.child(ui::word("save","另存为",t.accent).on_click(cx.listener(move|p,_,_,cx|
                        p.store.update(cx,|s,cx|s.save_as(&save,cx))))))
            })).into_any_element(),
            Body::Note(s) => { let line = || div().flex_1().h(px(1.)).bg(t.line); div().w_full().flex().items_center().gap(px(10.)).text_size(px(12.5)).text_color(t.soft).child(line()).child(s.clone()).child(line()).into_any_element() }
            Body::Task(s) => div().w_full().flex().justify_end().items_center().gap(px(7.)).text_size(px(13.5)).text_color(t.soft).child(icon(Icon::Clock, 15., t.soft)).child(format!("到点了：{s}")).into_any_element(),
            Body::Think => div().h(px(24.)).flex().items_center().gap(px(6.)).children((0..3).map(|k| div().mt(px(if self.tick % 3 == k { -6. } else { 0. })).child(ui::dot(t.accent)))).into_any_element(),
            Body::Steps(l, now) => {
                let (id, now, n, all) = (r.key.clone(), *now, l.len(), self.open.contains(&r.key));
                let blocked = self.store.read(cx).status == "blocked";
                let from = if all || n <= 4 { 0 } else if now { n - 3 } else { n };
                ui::sheet(cx).id("steps").px(px(16.)).py(px(11.)).flex().flex_col().gap(px(5.)).text_size(px(14.)).line_height(px(21.)).text_color(t.soft)
                    .when(n > 4, |d| d.role(Role::Button).cursor_pointer().on_click(cx.listener(move |p, _, _, cx| { if !p.open.remove(&id) { p.open.insert(id.clone()); } cx.notify() })).child(if all { "收起".to_string() } else if now { format!("前面做了 {} 步", n - 3) } else { format!("做了 {n} 步，点开看") }))
                    .children(l[from..].iter().enumerate().map(|(k, s)| { let last = now && from + k + 1 == n; div().flex().items_center().gap(px(8.)).when(last, |d| d.text_color(t.text).child(ui::dot(t.accent.opacity(if self.tick % 2 == 0 { 1. } else { 0.4 })))).child(div().flex_1().min_w_0().child(if !last { s.clone() } else if blocked { format!("等你确认：{s}") } else { format!("正在{}…", s.trim_end_matches('…')) })) })).into_any_element()
            }
        }
    }
    fn state(&self, t: &Theme, cx: &App) -> (Hsla, &'static str) {
        let s = self.store.read(cx);
        if s.status=="unavailable" { (t.amber,"未启用") } else if !s.online { (t.red, "连不上服务端") } else if !s.loaded { (t.soft, "正在连接…") } else if s.moving { (t.accent, "正在换一段…") }
        else { match (s.status.as_str(), s.mood) { ("off", _) => (t.soft, "没在运行"), ("blocked", _) => (t.amber, "在等你确认"), ("working", _) => (t.accent, "正在帮你做事"), (_, "done") => (t.green, "做完了"), (_, "idle") if s.halted => (t.green, "停下了"), (_, "sleeping") => (t.green, if self.owner.claude() { "休息ing" } else { "睡着了喵" }), _ => (t.green, "在休息") } }
    }
    fn background(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let s = self.store.read(cx);
        if !self.jobs_open { return None; }
        let mut jobs:Vec<_> = s.jobs.iter().flatten().collect();
        jobs.sort_by_key(|j|(!j.active,std::cmp::Reverse(j.at)));
        let t = theme(cx);
        let ready = !self.owner.claude() && !self.input.read(cx).e.text.trim().is_empty() && !self.tray.any() && s.conv.is_some();
        let hint = if self.owner.claude() { "两位助理的进度 · 切到基米奈安排 Helium 任务" } else if self.tray.any() { "附件请在主聊天里处理" } else if s.conv.is_none() { "发出第一条消息后，就可以安排后台任务" }
            else if ready { "Helium Medium · 查询与整理" } else { "在输入框写下任务，或直接发「后台查一下 Teams」" };
        Some(div().id("background").w_full().max_w(px(WIDE)).mx_auto().max_h(px(290.)).mb(px(8.)).rounded(px(14.)).bg(t.card)
            .border_1().border_color(t.line).overflow_y_scroll().px(px(14.)).py(px(8.)).text_size(px(13.)).text_color(t.soft)
            .child(div().flex().items_center().child(div().flex_1().child(hint))
                .when(ready && !s.submitting, |d| d.child(ui::word("delegate", "交给后台", t.accent).on_click(cx.listener(|p, _, _, cx| {
                    let text = p.input.read(cx).e.text.to_string();
                    if !p.tray.any() { p.store.update(cx, |s, cx| s.delegate(text, cx)); }
                }))))
                .when(s.submitting, |d| d.child("正在提交…"))
                .child(ui::word("hide-jobs", "收起", t.soft).on_click(cx.listener(|p, _, _, cx| { p.jobs_open = false; cx.notify(); }))))
            .child(self.activity_list(cx))
            .children(jobs.iter().map(|j| {
                let id = j.id.clone();
                let ask = format!("请复核后台报告 #{}，说明结论和依据，不要重新执行任务。", j.id);
                div().id(SharedString::from(j.id.clone())).py(px(7.)).border_t_1().border_color(t.line)
                    .child(div().flex().items_center().gap(px(8.)).child(div().flex_1().min_w_0().truncate().text_color(t.text).child(j.name.clone()))
                        .child(j.status.clone())
                        .when(j.active, |d| d.child(ui::word("stop-job", "停止这项", t.red).on_click(cx.listener(move |p, _, _, cx| p.store.update(cx, |s, cx| s.cancel_job(&id, cx))))))
                        .when(!j.active && j.status != "已停止", |d| d.child(ui::word("review-job", "请 Neon 复核", t.accent).on_click(cx.listener(move |p, _, _, cx| {
                            if p.tray.any() || !p.input.read(cx).e.text.trim().is_empty() { return p.store.update(cx, |s, cx| s.tell("请先处理输入框里的内容", cx)); }
                            p.jobs_open = false;
                            p.store.update(cx, |s, cx| { s.mode = "neon"; cx.emit(Did::Type(ask.clone())); cx.notify(); });
                        })))))
                    .when(!j.result.is_empty(), |d| d.child(div().pt(px(5.)).line_height(px(20.)).child(j.result.clone())))
            })))
    }
    fn strip(&self, s: &str, act: Option<Stateful<Div>>, t: &Theme) -> Div { div().w_full().max_w(px(WIDE)).mx_auto().mb(px(8.)).pl(px(16.)).pr(px(8.)).min_h(px(40.)).rounded(px(14.)).bg(t.card).border_1().border_color(t.line).flex().items_center().text_size(px(14.)).child(div().flex_1().min_w_0().py(px(6.)).child(s.to_string())).children(act) }
    fn field(&self, name: &'static str, i: &Entity<Input>, window: &Window, cx: &App) -> Div {
        let t = theme(cx);
        div().w_full().flex().flex_col().gap(px(6.)).child(div().text_size(px(13.)).text_color(t.soft).child(name)).child(div().w_full().px(px(14.)).py(px(9.)).rounded(px(12.)).bg(t.card).border_1().border_color(if i.focus_handle(cx).is_focused(window) { t.accent } else { t.edge }).line_height(px(24.)).child(i.clone()))
    }
    fn pairing(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = theme(cx);
        let s = self.store.read(cx);
        let busy = s.pairing;
        div().size_full().flex().flex_col().items_center().justify_center().child(div().w(px(360.)).max_w_full().px(px(16.)).flex().flex_col().items_center().gap(px(14.))
            .child(img(self.faces["received"].clone()).size(px(80.)))
            .child(div().text_size(px(21.)).font_weight(FontWeight::SEMIBOLD).child("连上基米奈"))
            .when(s.claiming, |d| d.child(div().text_color(t.soft).child("正在连上服务端…")))
            .when(!s.claiming, |d| d.when(!s.why.is_empty(), |d| d.child(div().text_center().text_size(px(14.)).text_color(t.red).child(s.why.clone())))
            .child(ui::button("setup-service","服务与配对",true,true,cx).w_full().on_click(|_,_,_| crate::store::setup()))
            .child(ui::button("claim", "连接已配置的服务", false, true, cx).w_full().on_click(cx.listener(|p, _, _, cx| p.store.update(cx, |s, cx| s.claim(cx)))))
            .child(div().pt(px(6.)).text_center().text_size(px(14.)).line_height(px(22.)).text_color(t.soft).child("首次使用请先配置本机或远程 Mac。已有服务也可以在下方填写地址和 8 位配对码。"))
            .child(self.field("地址", &self.host, window, cx)).child(self.field("配对码", &self.code, window, cx))
            .child(ui::button("pair", if busy { "正在配对…" } else { "配对" }, false, !busy, cx).w_full().when(!busy, |b| b.on_click(cx.listener(|p, _, _, cx| p.pair(cx)))))
            .child(div().min_h(px(24.)).text_center().text_size(px(13.5)).text_color(t.red).children(s.notice.as_ref().map(|n| n.0.clone())))))
    }
    /// 她要做收不回来的事时，先给你看清楚
    fn confirm(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = theme(cx);
        let s = self.store.read(cx);
        let a = s.current_ask()?.clone();
        let sending = s.deciding;
        // 刚弹出时不接受点击，免得误按
        let ready = !sending && self.born.as_ref().is_some_and(|b| b.0 == a.id && b.1.elapsed() >= Duration::from_millis(700));
        let tall = f32::from(window.viewport_size().height);
        let pic = tall > 620.;
        let decide = |yes: bool| { let id = a.id.clone(); cx.listener(move |p: &mut Self, _: &ClickEvent, _, cx| p.store.update(cx, |s, cx| s.decide(&id, yes, cx))) };
        let hide = a.id.clone();
        let mut fields = div().id("body").w_full().min_h_0().max_h(px(tall - if pic { 440. } else { 230. })).overflow_y_scroll().px(px(16.)).py(px(12.)).rounded(px(14.)).bg(t.back).flex().flex_col().gap(px(7.)).text_size(px(14.5)).line_height(px(23.));
        for (k, v) in &a.fields {
            let long = v.chars().count() > 60 || v.contains('\n') || k.chars().count() > 6;
            fields = fields.child(div().flex_none().w_full().flex().when(long, |d| d.flex_col()).child(div().flex_none().when(!long, |d| d.w(px(66.))).text_color(t.soft).child(k.clone())).child(div().flex_1().min_w_0().child(v.clone())));
        }
        if !a.body.is_empty() { fields = fields.child(div().flex_none().w_full().child(a.body.clone())) }
        let any = !a.fields.is_empty() || !a.body.is_empty();
        Some(div().id("over").absolute().inset_0().occlude().bg(black().opacity(0.45)).flex().items_center().justify_center().p(px(20.))
            .child(div().id("ask").role(Role::Dialog).aria_label(a.title.clone()).relative().w_full().max_w(px(480.)).rounded(px(24.)).bg(t.sheet).border_1().border_color(t.line).shadow_lg().p(px(20.)).flex().flex_col().gap(px(12.))
                .child(div().absolute().top(px(10.)).right(px(10.)).child(ui::round("hide", "先放着", Icon::Close, cx).on_click(cx.listener(move |p, _, _, cx| { let h = hide.clone(); p.store.update(cx, |s, cx| { s.hidden = Some(h); cx.notify() }) }))))
                .when(pic, |d| d.child(div().w_full().flex().justify_center().child(img(self.ask.clone()).w(px(262.)).h(px(182.)))))
                .child(div().w_full().text_center().text_size(px(19.)).line_height(px(27.)).font_weight(FontWeight::SEMIBOLD).child(a.title.clone()))
                .when(!a.note.is_empty(), |d| d.child(div().w_full().text_center().text_size(px(14.)).text_color(t.amber).child(a.note.clone())))
                .when(any, |d| d.child(fields))
                .child(div().w_full().pt(px(2.)).flex().gap(px(12.))
                    .child(ui::button("no", "拒绝", false, ready, cx).flex_1().when(ready, |b| b.on_click(decide(false))))
                    .child(ui::button("yes", if sending { "正在告诉她…" } else { "允许这一次" }, true, ready, cx).flex_1().when(ready, |b| b.on_click(decide(true))))))
            .into_any_element())
    }
    // Both labels keep their positions when the page and accent change.
    pub fn roles(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let split = crate::windows::split(cx);
        div().flex_none().flex().items_center().p(px(2.)).gap(px(1.)).rounded(px(10.)).bg(t.line.opacity(0.55))
            .children(crate::Agent::ALL.map(|a| {
                let active = a == self.owner;
                let action = if active { "当前" } else if split { "前往" } else { "切换到" };
                let shortcut = if a.claude() { "⌘2" } else { "⌘1" };
                div().id(a.who()).role(Role::Button).aria_label(format!("{action} {} {shortcut}", a.name()))
                    .on_mouse_down(MouseButton::Left, |_,w,_| w.prevent_default())
                    .w(px(60.)).h(px(24.)).rounded(px(8.)).flex().items_center().justify_center()
                    .text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap()
                    .when(active, |d| d.bg(t.card).text_color(t.accent).shadow_sm())
                    .when(!active, |d| d.text_color(t.soft).cursor_pointer().hover(|d| d.bg(t.card.opacity(0.65)))
                        .on_click(move |_,_,cx| crate::windows::show(a,false,cx)))
                    .child(a.name())
            }))
    }
    pub fn tile_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme(cx);
        let split = crate::windows::split(cx);
        ui::word("tile",if split {"合并"} else {"并排"},t.accent)
            .on_mouse_down(MouseButton::Left, |_,w,_| w.prevent_default())
            .aria_label(if split {"合并到当前窗口 ⌘3"} else {"左右并排聊天 ⌘3"})
            .on_click(cx.listener(|p,_,_,cx|crate::windows::toggle(p.owner,cx)))
    }
    fn plus(&self, cx: &mut Context<Self>) -> Stateful<Div> { ui::word("new", "＋ 新对话",theme(cx).accent).on_click(cx.listener(|p, _, window, cx| { p.shut(window, cx);p.today=false; if p.work.cover {p.work.hidden=true} p.store.update(cx, |s, cx| s.open(None, cx)) })) }
    fn drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        div().id("shade").absolute().inset_0().occlude().bg(black().opacity(0.25)).flex().on_click(cx.listener(|p, _, window, cx| p.shut(window, cx)))
            .child(div().id("drawer").occlude().h_full().w(px(280.)).max_w(relative(0.86)).bg(t.sheet).border_r_1().border_color(t.line).flex().flex_col()
                .child(div().flex_none().h(px(60.)).pr(px(12.)).flex().items_center().justify_end().child(self.plus(cx)))
                .child(self.side(280., window, cx).flex_1().min_h_0())).into_any_element()
    }
    pub fn shut(&mut self, window: &mut Window, cx: &mut Context<Self>) { self.talks = false; window.focus(&self.input.focus_handle(cx), cx); cx.notify() }
    pub fn toggle_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.store.read(cx).paired() { return; }
        self.leave_reading();
        // 宽窗口收起、展开左栏；放不下时从左边滑出来
        let all = f32::from(window.viewport_size().width);
        if all >= if self.work.open() { 1080. } else { 860. } { self.work.side = !self.work.side; self.talks = false } else if self.talks { return self.shut(window, cx) } else { self.talks = true }
        self.store.update(cx, |s, cx| s.refresh_side(cx)); cx.notify()
    }
    // GPUI anchors a bottom-aligned list *after* the last row while it
    // follows new messages. A relative scroll from there would spend its first
    // viewport of movement on blank space. Start at the visible top instead.
    fn scroll_chat(&self, delta: Pixels) {
        if delta == px(0.) { return }
        let at_end = self.list.logical_scroll_top().item_ix == self.list.item_count();
        if at_end {
            if delta < px(0.) { self.list.scroll_by(delta - self.list.viewport_bounds().size.height) }
        } else {
            self.list.scroll_by(delta)
        }
    }

    fn flip(&mut self, k: f32, cx: &mut Context<Self>) {
        if self.ux.immerse || !self.turn_work(k, cx) { self.scroll_chat(self.list.viewport_bounds().size.height * k) }
        cx.notify()
    }
}
impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::begin(self.owner, window.appearance(), cx);
        self.restore_focus(window, cx);
        let base = div().relative().size_full().bg(t.back).text_color(t.text).text_size(px(15.)).font_family(".SystemUIFont").track_focus(&self.focus).key_context("Page");
        if !self.store.read(cx).paired() {
            return base.on_action(cx.listener(|p, _: &NextBox, window, cx| { let n = if p.host.focus_handle(cx).is_focused(window) { &p.code } else { &p.host }; window.focus(&n.focus_handle(cx), cx) })).child(self.pairing(window, cx));
        }
        self.checkpoint_screen(cx);
        let (dot, state) = self.state(&t, cx);
        let s = self.store.read(cx);
        let has = self.tray.any() || !self.input.read(cx).e.text.trim().is_empty();
        let rows=s.activity_rows();
        let jobs=rows.iter().filter(|r|r["kind"]=="job").count();
        let status=self.progress(cx).filter(|_|rows.first().is_none_or(|r|r["kind"]!="blocked")).unwrap_or_else(||crate::overview::headline(&rows,state));
        let dot=if rows.first().is_some_and(|v|v["kind"]=="blocked") {t.amber} else if rows.is_empty() {dot} else {t.accent};
        let panel = self.coach_panel(cx).or_else(||self.appearance(cx)).or_else(|| self.background(cx));
        let mode = s.mode;
        let working = s.status == "working";
        let stop = working && !has;
        let on = !s.moving && (stop || has && self.tray.wait().is_none() && s.online && s.loaded && s.approval.is_none());
        let (face, empty, loaded, online) = (self.faces[s.mood].clone(), self.rows.is_empty(), s.loaded, s.online);
        let title = if s.title.is_empty() || self.today { None } else { Some(s.title.clone()) };
        let strip = if s.status=="unavailable" { Some(self.strip("服务端暂未启用 Claude",Some(ui::word("retry","重试",t.accent).on_click(cx.listener(|p,_,_,cx|p.store.update(cx,|s,cx|s.restart(cx))))),&t)) } else if !online { Some(self.strip("连不上服务，请检查服务状态或 Tailscale 连接", Some(ui::word("retry", "重试", t.accent).on_click(cx.listener(|p, _, _, cx| p.store.update(cx, |s, cx| s.restart(cx))))), &t)) }
            else if !self.owner.claude() && s.status == "off" { Some(self.strip("基米奈没在运行", Some(ui::word("wake", "叫醒她", t.accent).on_click(cx.listener(|p, _, _, cx| p.store.update(cx, |s, cx| s.wake(cx))))), &t)) }
            else if s.approval.as_ref().is_some_and(|a| s.hidden.as_ref() == Some(&a.id)) { Some(self.strip("她在等你确认", Some(ui::word("look", "查看", t.accent).on_click(cx.listener(|p, _, _, cx| p.store.update(cx, |s, cx| { s.hidden = None; cx.notify() })))), &t)) } else { None };
        let notice = self.notice(cx);
        let reading=self.ux.immerse;
        let bare = self.tray.any();
        crate::strips::begin(window,cx);
        crate::rich::FRAME.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let reduce=!self.motion(cx);
        self.input.update(cx, |i, _| { i.smooth=!reduce; i.bare = bare; i.hint(if bare { "想问什么？不写也能发" } else if working { "可以继续补充" } else { hint(self.owner) }) });
        let focused = self.input.focus_handle(cx).is_focused(window);
        let (at_end, sheet) = (self.list.is_following_tail() || self.list.is_scrolled_to_end().unwrap_or_else(||self.list.logical_scroll_top().item_ix>=self.list.item_count()), self.confirm(window, cx));
        // 三栏怎么分：左栏放得下就一直在；右边太窄时，工作区盖住聊天
        let all = f32::from(window.viewport_size().width);
        let working_pane = !reading && self.work.open();
        let side = !reading && self.work.side && all >= if working_pane { 1080. } else { 860. };
        let maximum=(all-if working_pane{780.}else{505.}).clamp(202.,356.);
        let left = if side {self.side_width(cx).min(maximum)} else {0.};
        let cover = working_pane && all - left < 780.;
        let right = if !working_pane { 0. } else if cover { all - left } else { ((all - left) * self.work.split).clamp(380., all - left - 380.) };
        self.work.cover = cover; self.work.edge = all - right;
        let pill = self.pill(left, window.viewport_size(), cx);
        let aside = self.aside_panel(left,window.viewport_size(),cx);
        let (tray, drop) = (self.tray(cx).map(|d| d.max_w(px(WIDE)).mx_auto()), self.drop_zone(cx));
        ui::set_room(false, all - left - if cover { 0. } else { right }); ui::set_room(true, right);
        let me = cx.entity();
        let picking = self.menu == Some(Menu::Model);
        let model = (!self.owner.claude()).then(|| { let name = MODELS.iter().find(|m| m.0 == mode).map_or("自动", |m| m.1);
            div().id("model").role(Role::Button).aria_label(format!("模型：{name}")).aria_expanded(picking).flex_none().h(px(32.)).my(px(-4.)).pl(px(11.)).pr(px(9.)).rounded(px(16.)).flex().items_center().gap(px(5.)).cursor_pointer().text_size(px(13.)).text_color(t.soft)
                .hover(move |s| s.bg(t.tint())).when(picking, |d| d.bg(t.tint())).on_click(cx.listener(|p, _, _, cx| { p.menu = Some(Menu::Model); cx.notify() })).child(name).child(icon(Icon::Fold, 10., t.soft)) });
        let models = (picking && model.is_some()).then(|| ui::menu(cx).right(px(56.)).bottom(px(54.)).w(px(250.)).on_mouse_down_out(cx.listener(|p, _, _, cx| p.close_menu(cx)))
            .children(MODELS.map(|(key, _, name, note)| div().id(key).role(Role::Button).aria_label(name).aria_selected(mode == key).px(px(11.)).py(px(7.)).rounded(px(9.)).cursor_pointer().hover(move |s| s.bg(t.accent.opacity(0.08))).flex().items_center()
                .on_click(cx.listener(move |p, _, window, cx| { p.menu = None; p.store.update(cx, |s, cx| { s.mode = key; cx.notify() }); window.focus(&p.input.focus_handle(cx), cx); cx.notify() }))
                .child(div().flex_1().min_w_0().child(div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).child(name)).child(div().text_size(px(12.)).line_height(px(17.)).text_color(t.soft).child(note)))
                .when(mode == key, |d| d.child(icon(Icon::Tick, 14., t.accent))))));
        let tools=if reading || panel.is_some(){None}else{self.tool_bar(cx)};
        let compact = all - left - right < 505.;
        let chat = div().h_full().flex_1().min_w_0().flex().flex_col()
            .when(reading,|d|d.child(self.reading_bar(cx)))
            .when(!reading,|d|d.child(div().flex_none().h(px(60.)).pl(px(if side { 20. } else if compact { 86. } else { 94. })).pr(px(if compact { 5. } else { 14. })).flex().items_center().gap(px(if compact { 4. } else { 10. })).border_b_1().border_color(t.line)
                .child(div().id("home-face").role(Role::Button).aria_label("今天与聊天").cursor_pointer().tooltip(ui::tip(if self.today {"回到聊天"} else {"今天"}))
                    .on_click(cx.listener(|p,_,_,cx|{p.today=!p.today;cx.notify()})).child(img(face).flex_none().size(px(if compact { 32. } else { 46. }))))
                .child(div().flex_1().min_w_0().flex().flex_col()
                    .child(div().flex().items_center().gap(px(10.)).child(self.roles(cx))
                        .when_some(title, |d,s| d.child(div().min_w_0().truncate().text_size(px(12.5)).text_color(t.soft).child(s))))
                    .child(div().id("state").pl(px(3.)).mt(px(2.)).role(Role::Button).aria_label(status.clone()).cursor_pointer().flex().items_center().gap(px(6.))
                        .text_size(px(12.5)).text_color(t.soft).on_click(cx.listener(|p,_,_,cx|p.toggle_jobs(cx)))
                        .child(self.beacon(dot,working&&online, state=="做完了",cx)).child(div().min_w_0().truncate().child(status))
                        .when(jobs>0,|d|d.child(div().flex_none().px(px(6.)).rounded_full().bg(t.tint()).text_color(t.accent).child(format!("后台 {jobs}")))).child("⌄")))
                .child(self.tile_button(cx))
                .when(!side, |d| d.when(all-right>=660.,|d|d.child(self.plus(cx))).child(ui::round("list", "会话", Icon::List, cx).on_click(cx.listener(|p, _, window, cx| p.toggle_side(window, cx)))))
                .when(!self.work.tabs.is_empty() && !working_pane, |d| d.child(ui::round("work", "打开右边", Icon::Side, cx).on_click(cx.listener(|p, _, _, cx| { p.work.hidden = false; cx.notify() }))))))
            .child(div().relative().flex_1().min_h_0()
                .when(self.today,|d|d.child(self.home(cx)))
                .when(!self.today,|d|d.child(reading::Transcript(cx.entity(),list(self.list.clone(), cx.processor(|p, i, window, cx| p.row(i, window, cx))).size_full())))
                .when(!self.today && empty, |d| d.child(div().absolute().inset_0().flex().items_center().justify_center().text_color(t.soft).child(if loaded { "新的一段，想说什么都行" } else if online { "正在连接…" } else { "" })))
                .when(!self.today && !at_end, |d| d.child(div().absolute().bottom(px(12.)).right(px(20.)).rounded_full().bg(t.sheet).border_1().border_color(t.line).shadow_md().child(match &self.reading.badge {
                    Some(preview) => ui::word("down",preview.clone(),t.accent),
                    None => ui::round("down", "回到最新", Icon::Down, cx)
                }.on_click(cx.listener(|p, _, _, cx| { p.list.set_follow_mode(FollowMode::Tail); p.list.scroll_to_end(); cx.notify() }))))))
            .children(strip)
            .when(!reading,|d|d.child(div().flex_none().w_full().px(px(24.)).pb(px(18.)).pt(px(8.)).children(panel).children(tray).children(tools)
                .child(div().w_full().max_w(px(WIDE)).mx_auto().relative().flex().items_end().gap(px(10.)).children(models)
                    .child(div().flex_1().min_w_0().pl(px(9.)).pr(px(if model.is_some() { 7. } else { 18. })).py(px(11.)).rounded(px(24.)).bg(t.card).border_1().border_color(if focused { t.accent } else { t.line }).line_height(px(24.)).flex().items_end().gap(px(6.))
                        .child(ui::word("input-tools","＋",t.soft).tooltip(ui::tip("输入工具  ⌘/")).aria_label("输入工具").text_size(px(18.)).py_0().px(px(4.)).h(px(24.))
                            .on_click(cx.listener(|p,_,w,cx|p.toggle_tools(w,cx))))
                        .child(div().flex_1().min_w_0().child(self.input.clone())).children(model))
                    .child(div().id("send").role(Role::Button).aria_label(if stop { "停下" } else { "发送" }).flex_none().size(px(46.)).rounded_full().flex().items_center().justify_center().map(|d| if stop { d.bg(t.card).border_1().border_color(t.edge) } else { d.bg(t.accent) })
                        .map(|d| if on { d.cursor_pointer().active(|d|d.opacity(0.72)).on_click(cx.listener(move |p, _, window, cx| { if stop { p.store.update(cx, |s, cx| s.stop(cx)) } else { p.input.update(cx, |i, cx| i.submit(cx)) } window.focus(&p.input.focus_handle(cx), cx) })) } else { d.opacity(0.45) })
                        .child(icon(if stop { Icon::Stop } else { Icon::Up }, if stop { 18. } else { 22. }, if stop { t.text } else { t.on }))))));
        let work = working_pane.then(|| self.work_pane(right, cover, cover && !side, cx));
        base.flex()
            .on_action(cx.listener(|p,_:&Commands,w,cx|p.commands(w,cx)))
            .on_action(cx.listener(|p,_:&ComposeTools,w,cx|p.toggle_tools(w,cx)))
            .on_action(cx.listener(|p,_:&Immerse,w,cx|p.toggle_reading(w,cx)))
            .on_action(cx.listener(|p, _: &PageUp, _, cx| p.flip(-0.85, cx)))
            .on_action(cx.listener(|p, _: &PageDown, _, cx| p.flip(0.85, cx)))
            .on_action(cx.listener(|p, _: &NewTalk, _, cx| p.store.update(cx, |s, cx| s.open(None, cx))))
            .on_action(cx.listener(|p, _: &Side, window, cx| p.toggle_side(window, cx)))
            .on_action(cx.listener(|p, _: &Talks, window, cx| p.toggle_side(window, cx)))
            .on_action(cx.listener(|p, _: &CloseTab, window, cx| if p.ux.palette{p.close_commands(window,cx)}else if p.ux.immerse{p.toggle_reading(window,cx)}else if p.work.open() { p.close_tab(p.work.at, cx) } else { window.remove_window() }))
            .on_action(cx.listener(|p, _: &Search, window, cx| { p.leave_reading();p.go_find(window, cx) }))
            .on_action(cx.listener(|p, _: &crate::Preferences, w, cx| {
                if p.ux.palette{p.commands(w,cx)} p.leave_reading();
                p.jobs_open=false;
                p.close_coach();
                p.menu=None;
                if p.work.cover {p.work.hidden=true}
                p.settings=true;
                w.focus(&p.input.focus_handle(cx),cx);
                cx.notify()
            }))
            .on_action(cx.listener(|p, _: &Escape, window, cx| if p.escape_layer(window,cx) {} else if p.menu.take().is_some() { cx.notify() } else if p.leave_find(window, cx) {} else if p.talks { p.shut(window, cx) } else if (p.settings || p.jobs_open) && p.store.read(cx).current_ask().is_none() {p.settings=false;p.jobs_open=false;window.focus(&p.input.focus_handle(cx),cx);cx.notify()} else { p.store.update(cx, |s, cx| { s.hidden = s.approval.as_ref().map(|a| a.id.clone()); cx.notify() }); window.focus(&p.input.focus_handle(cx), cx) }))
            .when(side, |d| d.child(div().flex_none().w(px(left)).h_full().bg(t.card.blend(t.accent.opacity(0.04))).border_r_1().border_color(t.line).flex().flex_col()
                .child(div().flex_none().h(px(60.)).pr(px(10.)).flex().items_center().justify_end().child(self.plus(cx)))
                .child(self.side(left, window, cx).flex_1().min_h_0())))
            .when(!cover, |d| d.child(chat)).children(work)
            // GPUI 0.3 converts an external drag into MouseMove after updating
            // modality. Following a keyboard shortcut its hit tests otherwise
            // suppress the drop. Replay just the first motion, never a click.
            .on_drag_move::<ExternalPaths>(|e,window,cx| {
                if window.last_input_was_keyboard() {
                    let motion=e.event.clone();
                    window.defer(cx,move |window,cx| {
                        if cx.has_active_drag() && window.last_input_was_keyboard() {
                            window.dispatch_event(PlatformInput::MouseMove(motion),cx);
                        }
                    });
                }
            })
            .on_drop(cx.listener(|p, l: &ExternalPaths, window, cx| p.drop_files(l.paths(), window, cx)))
            // 点别处、滚动时，选字旁边的按钮就收起来
            .capture_any_mouse_down(cx.listener(|p, ev: &MouseDownEvent, _, cx| if !(p.tray.pick.is_some() && p.tray.pill.contains(&ev.position)) { p.tray.pick = None; p.unlight(cx); cx.notify() }))
            .on_action(cx.listener(|p, _: &crate::input::Copy, _, cx| p.copy_lit(cx)))
            .child(canvas(|_, _, _| (), { let me = me.clone(); move |_, _, window, cx| {
                me.read(cx).prepare_neighbors(window, cx);
                let m = me.clone(); window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| if phase == DispatchPhase::Capture && m.read(cx).tray.pick.is_some() { m.update(cx, |p, cx| { p.tray.pick = None; cx.notify() }) });
                let m = me.clone(); window.on_mouse_event(move |ev: &MouseMoveEvent, phase, w, cx| if working_pane && phase == DispatchPhase::Capture { m.update(cx, |p, cx| p.stretch(w, ev.position, false, cx)) });
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| if phase == DispatchPhase::Bubble { let (m, at) = (me.clone(), ev.position); window.defer(cx, move |w, cx| m.update(cx, |p, cx| p.stretch(w, at, true, cx))) });
            } }).absolute().size_0())
            // 拖中间那条线，改两边的宽度
            .child(canvas(|_, _, _| (), move |_, _, window, cx| if me.read(cx).work.dragging {
                let m = me.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| if phase == DispatchPhase::Bubble { m.update(cx, |p, cx| { p.work.split = ((all - f32::from(ev.position.x)) / (all - left)).clamp(0.25, 0.75); cx.notify() }) });
                let m = me.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| if phase == DispatchPhase::Bubble { m.update(cx, |p, cx| { p.work.dragging = false; cx.notify() }) });
            }).absolute().size_0())
            .when(side,|d|d.child(self.resize_side(left,maximum,cx)))
            .when(self.talks && !side, |d| d.child(self.drawer(window, cx)))
            .children(notice).children(aside).children(pill).children(self.chapters(cx))
            .children(self.context_menu(window,cx)).children(self.palette(window,cx)).children(sheet).children(drop)
    }
}
pub fn bind_keys(cx: &mut App) { cx.bind_keys([KeyBinding::new("cmd-k", Commands, None), KeyBinding::new("cmd-/", ComposeTools, None), KeyBinding::new("cmd-shift-f", Immerse, None), KeyBinding::new("pageup", PageUp, None), KeyBinding::new("pagedown", PageDown, None), KeyBinding::new("cmd-n", NewTalk, None), KeyBinding::new("cmd-l", Talks, None), KeyBinding::new("cmd-\\", Side, None), KeyBinding::new("cmd-f", Search, None), KeyBinding::new("cmd-w", CloseTab, None), KeyBinding::new("escape", Escape, None), KeyBinding::new("tab", NextBox, None)]); }
