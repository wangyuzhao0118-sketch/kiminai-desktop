//! 左栏：搜索、几个入口、按天分好的会话（能改名），和底下那叠待办卡片。
use crate::{chat::{Menu, Page}, day, input::{Changed, Enter, Input, Sent}, store::{Did, Said, Talk, Todo, said, talks}, theme::{Theme, theme}, ui::{self, Icon, icon}};
use gpui::{prelude::*, *};
use std::{ops::Range, time::Duration};

/// 搜到了什么；said 是 None 说明 mini 上还是旧版，只能搜你说过的
struct Hits { q: String, talks: Vec<Talk>, said: Option<Vec<Said>>, bad: Option<String> }
pub struct Find { scroll: [ScrollHandle; 2], input: Entity<Input>, hits: Option<Hits>, job: Option<Task<()>>, name: Entity<Input>, naming: Option<(String, String)>, _subs: Vec<Subscription> }
impl Find {
    pub fn new(cx: &mut Context<Page>) -> Self {
        let input = cx.new(|cx| Input::new("搜聊天", "搜聊天", Enter::Next, cx));
        let name = cx.new(|cx| Input::new("留空就用自动取的", "会话名字", Enter::Next, cx));
        let subs = vec![
            cx.subscribe(&input, |p: &mut Page, _, _: &Changed, cx| p.look_up(Duration::from_millis(250), cx)),
            cx.subscribe(&input, |p: &mut Page, _, _: &Sent, cx| p.look_up(Duration::ZERO, cx)),
        ];
        Find { scroll: Default::default(), input, hits: None, job: None, name, naming: None, _subs: subs }
    }
    pub fn bind(&self, window: &mut Window, cx: &mut Context<Page>) -> Vec<Subscription> {
        let name = &self.name;
        vec![
            cx.subscribe_in(name, window, |p: &mut Page, _, _: &Sent, window, cx| { p.named(cx); window.focus(&p.input.focus_handle(cx), cx) }),
            cx.on_blur(&name.focus_handle(cx), window, |p: &mut Page, _, cx| p.named(cx)),
        ]
    }
}
/// 找到的词在哪几处，用来变色
fn marks(s: &str, q: &str) -> Vec<Range<usize>> {
    let low = s.to_lowercase();
    if low.len() != s.len() { return vec![]; }
    let mut l: Vec<Range<usize>> = q.to_lowercase().split_whitespace().flat_map(|k| low.match_indices(k).map(|(i, k)| i..i + k.len()).collect::<Vec<_>>()).filter(|r| s.is_char_boundary(r.start) && s.is_char_boundary(r.end)).collect();
    l.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = vec![];
    for r in l { match out.last_mut() { Some(o) if r.start <= o.end => o.end = o.end.max(r.end), _ => out.push(r) } }
    out
}
fn lit(s: &str, q: &str, t: &Theme) -> StyledText { StyledText::new(s.to_string()).with_highlights(marks(s, q).into_iter().map(|r| (r, HighlightStyle { color: Some(t.accent), font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() })).collect::<Vec<_>>()) }

/// 待办卡片：平时只占一行，点开铺平；勾掉的先打勾，再滑出去，后面的顶上来
#[derive(Default)]
pub struct Deck { pub picked: Option<String>, going: Vec<Going>, old: bool, scroll: ScrollHandle }
struct Going { todo: Todo, at: usize, away: bool }
const GAP: f32 = 7.;
fn bouncy() -> SpringConfig { SpringConfig::new(360., 27., 1.) }
/// 截止怎么写，急不急：3 是过了，2 是今天，1 是明后天
pub fn due_text(x: &Todo, today: i64) -> (String, u8) {
    let Some(d) = x.until() else { return (x.due.clone(), 0) };
    let k = if d < today { 3 } else if d == today { 2 } else if d <= today + 2 { 1 } else { 0 };
    // 话里的“今晚”是发消息那天的，隔了一天就换成日期
    let clock = x.due.char_indices().find_map(|(i, _)| x.due.get(i..i + 5).filter(|c| c.as_bytes()[2] == b':' && day::moment(c).is_some())).unwrap_or("");
    let near = day::near(d, today);
    let when = if near.is_empty() || k == 3 { day::day_text(d) } else { near.to_string() };
    (format!("{}{when} {clock}", if k == 3 { "过了：" } else { "" }).trim_end().to_string(), k)
}
/// 每张卡放在哪：（离顶上多远，多高）；还有一共多高
fn places(tall: &[f32]) -> (Vec<(f32, f32)>, f32) { let mut y = 0.; let l = tall.iter().map(|h| { let p = (y, *h); y += h + GAP; p }).collect(); (l, (y - GAP).max(0.)) }
/// 这段字折成几行
fn rows(s: &str, size: f32, wide: f32, window: &Window) -> f32 {
    let run = TextRun { len: s.len(), font: font(".SystemUIFont"), color: black(), background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_text(s.to_string().into(), px(size), &[run], Some(px(wide)), None).map_or(1., |l| l.iter().map(|l| l.wrap_boundaries().len() + 1).sum::<usize>() as f32)
}

impl Page {
    // ---------- 搜索 ----------
    pub fn go_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all = f32::from(window.viewport_size().width);
        let seen = self.talks || self.work.side && all >= if self.work.open() { 1080. } else { 860. };
        if !seen { self.toggle_side(window, cx) }
        window.focus(&self.find.input.focus_handle(cx), cx); cx.notify()
    }
    /// 按 Esc：先收起改名，再清掉搜索；都没有就交给别处
    pub fn leave_find(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.find.naming.take().is_none() {
            if self.find.input.read(cx).e.text.is_empty() && !self.find.input.focus_handle(cx).is_focused(window) { return false; }
            self.find.input.update(cx, |i, cx| i.set("", cx));
        }
        window.focus(&self.input.focus_handle(cx), cx); cx.notify(); true
    }
    fn look_up(&mut self, wait: Duration, cx: &mut Context<Self>) {
        let q = self.find.input.read(cx).e.text.trim().to_string();
        if q.is_empty() { self.find.hits = None; self.find.job = None; return cx.notify(); }
        let s = self.store.clone();
        self.find.job = Some(cx.spawn(async move |me, cx| {
            cx.background_executor().timer(wait).await;
            let (a, b) = s.read_with(cx, |s, _| { let k = crate::net::quote(&q); (s.get(format!("/v1/conversations?q={k}")), s.get(format!("/v1/find?q={k}"))) });
            let (a, b) = futures::join!(a, b);
            let bad = a.as_ref().err().map(|e| e.text.clone());
            let hits = Hits { talks: a.map_or(vec![], |v| talks(&v)), said: b.ok().map(|v| said(&v)), bad, q };
            me.update(cx, |p: &mut Page, cx| { p.find.hits = Some(hits); cx.notify() }).ok();
        }));
        cx.notify()
    }
    fn found(&self, cx: &mut Context<Self>) -> Div {
        let t = theme(cx);
        let l = div().flex_none().w_full().flex().flex_col().gap(px(1.));
        let note = |s: &str| div().px(px(10.)).py(px(8.)).text_size(px(13.5)).line_height(px(20.)).text_color(t.soft).child(s.to_string());
        let head = |s: &str| div().px(px(10.)).pt(px(10.)).pb(px(4.)).text_size(px(12.5)).text_color(t.soft).child(s.to_string());
        let Some(h) = &self.find.hits else { return l.child(note("正在找…")) };
        if let Some(e) = &h.bad { return l.child(note(e)); }
        let said = h.said.as_deref().unwrap_or(&[]);
        if h.talks.is_empty() && said.is_empty() { return l.child(note(&format!("没有找到“{}”", h.q))); }
        let now = self.store.read(cx).conv.clone();
        let today = day::local(day::now()).0;
        let row = |id: SharedString, name: String| div().id(id).role(Role::Button).aria_label(name).flex_none().w_full().px(px(10.)).py(px(7.)).rounded(px(9.)).cursor_pointer().hover(move |s| s.bg(t.accent.opacity(0.06)));
        l.when(!h.talks.is_empty(), |d| d.child(head("会话")).children(h.talks.iter().take(6).map(|c| { let (id, on) = (c.id.clone(), now.as_ref() == Some(&c.id));
                row(format!("t{}", c.id).into(), c.title.clone()).when(on, |d| d.bg(t.tint())).text_size(px(14.)).line_height(px(20.)).truncate().child(lit(&c.title, &h.q, &t)).on_click(cx.listener(move |p, _, window, cx| { p.shut(window, cx);p.today=false;if p.work.cover {p.work.hidden=true} if !on { p.store.update(cx, |s, cx| s.open(Some(id.clone()), cx)) } })) })))
            .when(!said.is_empty(), |d| d.child(head("聊过的话")).children(said.iter().enumerate().map(|(k, x)| { let (n, spot) = (x.day, (x.conv.clone(), x.id));
                let when = day::near(x.day, today); let when = if when.is_empty() { let (_, m, d) = day::date(x.day); format!("{m}月{d}日") } else { when.into() };
                row(format!("s{k}").into(), format!("{}：{}", if x.mine { "你" } else { "她" }, x.cut)).flex().flex_col().gap(px(2.))
                    .child(div().w_full().flex().gap(px(6.)).text_size(px(11.5)).text_color(t.soft).child(div().flex_none().child(if x.mine { "你说" } else { "她说" })).child(div().flex_1().min_w_0().truncate().child(x.title.clone())).child(div().flex_none().child(when)))
                    .child(div().w_full().text_size(px(13.)).line_height(px(19.)).line_clamp(3).text_ellipsis().child(lit(&x.cut, &h.q, &t)))
                    .on_click(cx.listener(move |p, _, window, cx| { p.shut(window, cx); p.show_day(n, Some(spot.clone()), cx) })) })))
    }

    // ---------- 改名 ----------
    fn name_it(&mut self, id: String, title: String, window: &mut Window, cx: &mut Context<Self>) {
        self.find.name.update(cx, |i, cx| { i.set(&title, cx); i.e.sel = 0..i.e.text.len(); cx.notify() });
        self.find.naming = Some((id, title)); window.focus(&self.find.name.focus_handle(cx), cx); cx.notify()
    }
    fn named(&mut self, cx: &mut Context<Self>) {
        let Some((id, was)) = self.find.naming.take() else { return };
        let new: String = self.find.name.read(cx).e.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
        if new != was { self.store.update(cx, |s, cx| s.rename(&id, &new, cx)) }
        cx.notify()
    }

    // ---------- 左栏 ----------
    fn doors(&self,cx:&Context<Self>)->Div {
        let t=theme(cx);
        let row=||div().flex().gap(px(3.));
        let door=|id:&'static str,name:&'static str,k:Icon,on:bool|div().id(id).role(Role::Button).aria_label(name).aria_selected(on)
            .flex_1().min_w_0().h(px(34.)).px(px(9.)).rounded(px(9.)).flex().items_center().gap(px(7.)).cursor_pointer().text_size(px(13.5))
            .map(|d|if on {d.bg(t.tint()).font_weight(FontWeight::SEMIBOLD)} else {d.hover(move|s|s.bg(t.accent.opacity(0.06)))})
            .child(icon(k,16.,if on {t.accent} else {t.soft})).child(name);
        div().flex_none().px(px(8.)).flex().flex_col().gap(px(3.))
            .child(row().child(door("today","今天",Icon::Sun,self.today).on_click(cx.listener(|p,_,w,cx|{p.shut(w,cx);p.today=true;p.work.hidden=true})))
                .child(door("plans","日程",Icon::Bell,false).on_click(cx.listener(|p,_,w,cx|{p.shut(w,cx);p.show_plans(None,w,cx)}))))
            .child(row().child(door("learn","学习",Icon::Learn,false).on_click(cx.listener(|p,_,w,cx|{p.shut(w,cx);if p.work.cover{p.work.hidden=true}p.open_coach("learn",-1,cx)})))
                .child(door("files","文件",Icon::Box,false).on_click(cx.listener(|p,_,w,cx|{p.shut(w,cx);p.show_files(cx)}))))
    }
    /// “对话”这一行，右边是月历和收藏；旧版的 mini 没有这两样
    fn talks_head(&self,cx:&Context<Self>)->Div {
        let t=theme(cx);
        let s=self.store.read(cx);
        let open=s.kept("side:days")==Some("1");
        let small=|id:&'static str,name:&'static str,k:Icon,on:bool|div().id(id).role(Role::Button).aria_label(name).size(px(28.)).rounded(px(8.)).flex().items_center().justify_center().cursor_pointer()
            .hover(move|s|s.bg(t.tint())).when(on,|d|d.bg(t.tint())).tooltip(ui::tip(name)).child(icon(k,15.,if on {t.accent} else {t.soft}));
        div().flex_none().pl(px(18.)).pr(px(10.)).pt(px(10.)).pb(px(2.)).flex().items_center().text_size(px(12.5)).text_color(t.soft).child(div().flex_1().child("对话"))
            .when(s.days.is_some(),|d|d.child(small("fold",if open {"收起月历"} else {"按天看"},Icon::Cal,open).on_click(cx.listener(move|p,_,_,cx|p.store.update(cx,|s,cx|s.keep("side:days",Some(if open {"0"} else {"1"}.into()),cx)))))
                .child(small("stars","收藏",Icon::Star,false).on_click(cx.listener(|p,_,w,cx|{p.shut(w,cx);p.show_stars(cx)}))))
    }
    fn more(&self,cx:&Context<Self>)->Div {
        let t=theme(cx);
        let open=self.menu==Some(Menu::More);
        let busy=self.store.read(cx).jobs.iter().flatten().filter(|j|j.active).count();
        let pick=|id,name,go:fn(&mut Page,&mut Window,&mut Context<Page>)|ui::item(id,name,cx).on_click(cx.listener(move|p,_,w,cx|{
            p.menu=None;p.shut(w,cx);go(p,w,cx)
        }));
        div().relative().w_full()
            .child(div().id("more").role(Role::Button).aria_label("设置与更多").aria_expanded(open).w_full().h(px(36.)).px(px(10.)).rounded(px(9.)).flex().items_center().gap(px(9.)).cursor_pointer().text_size(px(13.5))
                .hover(move|s|s.bg(t.accent.opacity(0.06))).when(open,|d|d.bg(t.tint())).on_click(cx.listener(|p,_,_,cx|{p.menu=Some(Menu::More);cx.notify()}))
                .child(icon(Icon::Tune,17.,t.soft)).child(div().flex_1().child("设置与更多")).when(busy>0,|d|d.child(ui::dot(t.accent))))
            .when(open,|d|d.child(ui::menu(cx).left_0().right_0().bottom(px(42.)).on_mouse_down_out(cx.listener(|p,_,_,cx|p.close_menu(cx)))
                .child(pick("tasks","后台任务",|p,_,cx|p.toggle_jobs(cx)).when(busy>0,|d|d.child(div().text_size(px(12.)).text_color(t.accent).child(format!("{busy} 项在做")))))
                .child(pick("memory","记忆与隐私",|p,_,cx|p.show_memory(cx)))
                .child(pick("privacy","这段对话的隐私",|p,_,cx|{if p.work.cover {p.work.hidden=true}p.open_coach("conversation",-1,cx)}))
                .child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(t.line))
                .child(pick("settings","设置",|p,_,cx|{p.jobs_open=false;p.close_coach();if p.work.cover {p.work.hidden=true}p.settings=!p.settings;cx.notify()}))))
    }
    /// 点菜单外面只收起菜单，不会顺手点到底下的东西
    pub fn close_menu(&mut self,cx:&mut Context<Self>) {self.menu=None;cx.stop_propagation();cx.notify()}
    pub fn side(&mut self, wide: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = theme(cx);
        let today = day::local(day::now()).0;
        let any = !self.find.input.read(cx).e.text.is_empty();
        let on = self.find.input.focus_handle(cx).is_focused(window);
        let search = div().flex_none().mx(px(12.)).mb(px(8.)).h(px(34.)).px(px(10.)).rounded(px(11.)).bg(t.card).border_1().border_color(if on { t.accent } else { t.line }).flex().items_center().gap(px(7.)).text_size(px(14.)).line_height(px(20.))
            .child(icon(Icon::Find, 15., t.soft)).child(div().flex_1().min_w_0().overflow_hidden().child(self.find.input.clone()))
            .when(any, |d| d.child(div().id("clear").role(Role::Button).aria_label("清掉搜索").flex_none().size(px(20.)).rounded(px(6.)).flex().items_center().justify_center().cursor_pointer().hover(move |s| s.bg(t.tint())).on_click(cx.listener(|p, _, window, cx| { p.leave_find(window, cx); })).child(icon(Icon::Close, 10., t.soft))));
        let mut l = div().id(if any { "found" } else { "talks" }).flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.find.scroll[any as usize]).flex().flex_col().gap(px(1.)).px(px(8.)).pb(px(12.));
        if any { l = l.child(self.found(cx)); return div().flex().flex_col().h_full().child(search).child(l); }
        l = l.children(self.calendar(cx));
        let s = self.store.read(cx);
        let mut last = None;
        match &s.talks {
            None => l = l.child(div().p(px(12.)).text_color(t.soft).text_size(px(13.5)).child("正在取…")),
            Some(v) if v.is_empty() => l = l.child(div().p(px(12.)).text_color(t.soft).text_size(px(13.5)).child("还没有聊过")),
            Some(v) => for (i, c) in v.iter().enumerate() {
                let (d, m) = day::local(c.at);
                let group=d.max(today-2); if last != Some(group) {last=Some(group); let n=day::near(d,today); l = l.child(div().flex_none().px(px(10.)).pt(px(if i == 0 { 4. } else { 14. })).pb(px(4.)).text_size(px(12.5)).text_color(t.soft).child(if n.is_empty() { "更早".to_string() } else { n.to_string() })) }
                if self.find.naming.as_ref().is_some_and(|n| n.0 == c.id) { l = l.child(ui::field(&self.find.name, window, cx).flex_none().py(px(5.)).px(px(9.)).rounded(px(9.)).line_height(px(20.)).max_h(px(72.)).overflow_hidden()); continue; }
                let (id, on, id2, title) = (c.id.clone(), !self.today && s.conv.as_ref() == Some(&c.id), c.id.clone(), c.title.clone());
                let (now, when) = (s.conv.as_ref() == Some(&c.id), if day::near(d, today).is_empty() { day::stamp(d, today) } else { day::clock(m) });
                l = l.child(div().id(SharedString::from(c.id.clone())).group("talk").relative().flex_none().px(px(10.)).py(px(6.)).rounded(px(9.)).cursor_pointer().flex().items_center().gap(px(8.)).text_size(px(14.)).line_height(px(20.)).map(|d| if on { d.bg(t.tint()).font_weight(FontWeight::MEDIUM) } else { d.hover(move |s| s.bg(t.accent.opacity(0.06))) })
                    .child(ui::under("open", c.title.clone()).aria_selected(on).on_click(cx.listener(move |p, _, window, cx| { p.shut(window, cx);p.today=false;if p.work.cover {p.work.hidden=true} if !now { p.store.update(cx, |s, cx| s.open(Some(id.clone()), cx)) } })))
                    .child(div().flex_1().min_w_0().truncate().child(c.title.clone()))
                    // 平时是时间，鼠标放上来换成改名的笔
                    .child(div().relative().flex_none().min_w(px(32.)).h(px(20.)).child(div().h_full().flex().items_center().justify_end().text_size(px(11.5)).text_color(t.soft).group_hover("talk", |s| s.opacity(0.)).child(when))
                        .child(div().id("name").role(Role::Button).aria_label(format!("给“{}”改名", c.title)).absolute().top(px(-2.)).right(px(-4.)).size(px(24.)).rounded(px(7.)).flex().items_center().justify_center().opacity(0.).group_hover("talk", |s| s.opacity(1.)).hover(move |s| s.bg(t.accent.opacity(0.16)))
                            .cursor_pointer().occlude().on_click(cx.listener(move |p, _, window, cx| { cx.stop_propagation(); p.name_it(id2.clone(), title.clone(), window, cx) })).child(icon(Icon::Pen, 13., t.soft)))));
            }
        }
        let deck=self.deck(wide - 16.,window,cx);
        div().flex().flex_col().h_full().child(search).child(self.doors(cx)).child(self.talks_head(cx)).child(l)
            .child(div().flex_none().w_full().border_t_1().border_color(t.line).px(px(8.)).py(px(6.)).children(deck).child(self.more(cx)))
    }

    // ---------- 待办卡片 ----------
    fn check(&mut self, x: &Todo, at: usize, cx: &mut Context<Self>) {
        if self.deck.going.iter().any(|g| g.todo.id == x.id) { return; }
        self.deck.going.push(Going { todo: x.clone(), at, away: false }); if self.deck.picked.as_ref() == Some(&x.id) { self.deck.picked = None }
        let id = x.id.clone();
        self.store.update(cx, |s, cx| s.tick(&id, true, cx));
        cx.spawn(async move |me, cx| {
            cx.background_executor().timer(Duration::from_millis(480)).await; // 看清打了勾
            me.update(cx, |p: &mut Page, cx| { for g in &mut p.deck.going { if g.todo.id == id { g.away = true } } cx.notify() }).ok();
            cx.background_executor().timer(Duration::from_millis(300)).await;
            me.update(cx, |p: &mut Page, cx| { p.deck.going.retain(|g| g.todo.id != id); cx.notify() }).ok();
        }).detach();
    }
    /// 没做的，加上刚勾掉、还没走的那几条；后面的数：0 平常，1 刚勾上，2 正滑出去
    pub fn todos(&self, s: &crate::store::Store) -> Vec<(Todo, u8)> {
        let mut l: Vec<(Todo, u8)> = s.todo.iter().filter(|x| !self.deck.going.iter().any(|g| g.todo.id == x.id)).map(|x| (x.clone(), 0)).collect();
        for g in &self.deck.going { l.insert(g.at.min(l.len()), (g.todo.clone(), if g.away { 2 } else { 1 })) }
        l
    }
    fn deck(&self, wide: f32, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let t = theme(cx);
        let today = day::local(day::now()).0;
        let s = self.store.read(cx);
        let l = self.todos(s);
        if l.is_empty() && s.done.is_empty() { return None; }
        let (open, n) = (s.kept("side:todo") == Some("1"), s.todo.len());
        let old = open && self.deck.old && !s.done.is_empty();
        let late = s.todo.iter().filter(|x| due_text(x, today).1 == 3).count();
        let tall = f32::from(window.viewport_size().height);
        let top = (tall * 0.46).min(tall - if s.days.is_some() && s.kept("side:days") == Some("1") { 550. } else { 340. }).max(150.);
        let head = div().relative().flex_none().w_full().h(px(36.)).px(px(10.)).rounded(px(9.)).hover(move |s| s.bg(t.accent.opacity(0.06))).flex().items_center().gap(px(9.)).text_size(px(13.5))
            .child(ui::under("fan", if open { "收起待办" } else { "展开待办" }).aria_expanded(open).on_click(cx.listener(move |p, _, _, cx| p.fan(!open, cx))))
            .child(ring(0, t.soft, &t)).child(if old { "做完的".to_string() } else if n > 0 { format!("待办 {n}") } else { "待办都做完了".into() })
            .when(late > 0 && !old, |d| d.child(div().text_size(px(12.)).text_color(t.red).child(format!("{late} 件过期")))).child(div().flex_1())
            .when(open && !s.done.is_empty(), |d| d.child(ui::word("old", if old { "看没做的".to_string() } else { format!("做完 {}", s.done.len()) }, t.soft).occlude().text_size(px(12.5)).font_weight(FontWeight::NORMAL).px(px(4.)).py(px(3.)).on_click(cx.listener(|p, _, _, cx| { cx.stop_propagation(); p.deck.old = !p.deck.old; cx.notify() }))))
            .child(div().relative().top(px(if open { 0. } else { 1. })).child(icon(if open { Icon::Fold } else { Icon::Above }, 13., t.soft)));
        if !open { return Some(div().w_full().child(head)); }
        let body = if old {
            div().id("old").w_full().max_h(px(top)).overflow_y_scroll().flex().flex_col().gap(px(1.)).children(s.done.iter().map(|x| { let (id, text) = (x.id.clone(), x.text.clone());
                div().id(SharedString::from(x.id.clone())).role(Role::Button).aria_label(format!("撤回：{text}")).flex_none().w_full().px(px(10.)).py(px(6.)).rounded(px(9.)).cursor_pointer().hover(move |s| s.bg(t.accent.opacity(0.06))).flex().gap(px(9.)).text_size(px(13.5)).line_height(px(19.)).text_color(t.soft)
                    .on_click(cx.listener(move |p, _, _, cx| { p.store.update(cx, |s, cx| s.tick(&id, false, cx)); if p.store.read(cx).done.is_empty() { p.deck.old = false } cx.notify() }))
                    .child(div().pt(px(1.)).child(ring(1, t.soft, &t))).child(div().flex_1().min_w_0().line_clamp(2).text_ellipsis().line_through().child(text)) })).into_any_element()
        } else {
            let col = wide - 12. - 28. - 12.; // 左边留给勾，右边留空
            let tall: Vec<f32> = l.iter().map(|(x, _)| {
                let picked = self.deck.picked.as_ref() == Some(&x.id);
                let r = rows(&x.text, 13.5, col, window);
                let mut h = 20. + if picked { r } else { r.min(3.) } * 19. + if x.due.is_empty() { 0. } else { 19. };
                if picked { for (s, most) in [(&x.from, 2.), (&x.quote, 5.)] { if !s.is_empty() { h += rows(s, 12.5, col, window).min(most) * 18. + 6. } } h += 36. }
                h
            }).collect();
            // 正在滑出去的那张不占地方，后面的跟着顶上来
            let still: Vec<f32> = l.iter().zip(&tall).filter(|(x, _)| x.1 < 2).map(|(_, h)| *h).collect();
            let (spots, sum) = places(&still);
            let mut k = 0;
            let mut cards: Vec<AnyElement> = l.iter().zip(&tall).enumerate().map(|(i, ((x, going), h))| {
                let spot = if *going < 2 { k += 1; spots[k - 1] } else { (spots.get(k).map_or(sum, |s| s.0), *h) };
                self.card(i, x, *going, spot, wide, today, cx)
            }).collect();
            cards.reverse(); // 最上面那张最后画
            div().id("deck").mx(px(-6.)).px(px(6.)).max_h(px(top)).overflow_y_scroll().track_scroll(&self.deck.scroll).child(div().relative().w_full().children(cards).with_spring("tall", SpringAnimation::new(bouncy()).to(px(sum + 3.)).with_epsilon(0.4), |d, h| d.h(h.max(px(0.))))).into_any_element()
        };
        Some(div().flex_none().w_full().flex().flex_col().gap(px(4.)).overflow_hidden().child(body).child(head))
    }
    fn fan(&mut self, open: bool, cx: &mut Context<Self>) { self.deck.picked = None; self.deck.scroll.set_offset(point(px(0.), px(0.))); self.store.update(cx, |s, cx| s.keep("side:todo", open.then(|| "1".into()), cx)); cx.notify() }
    /// 圆圈，点了就是做完；k 是急不急
    pub fn tick(&self, i: usize, x: &Todo, going: u8, k: u8, cx: &Context<Self>) -> Stateful<Div> {
        let (t, me) = (theme(cx), x.clone());
        div().id("tick").role(Role::CheckBox).aria_label(format!("做完了：{}", x.text)).aria_toggled(if going > 0 { Toggled::True } else { Toggled::False }).flex_none().size(px(28.)).rounded(px(9.)).flex().items_center().justify_center()
            .when(going == 0 && !x.id.is_empty(), |d| d.cursor_pointer().occlude().hover(move |s| s.bg(t.tint())).on_click(cx.listener(move |p, _, _, cx| { cx.stop_propagation(); p.check(&me, i, cx) })))
            .child(ring((going > 0) as u8, if going > 0 { t.accent } else if k >= 2 { t.red } else { t.edge }, &t))
    }
    /// 点开一条待办后能做的两件事
    pub fn acts(&self, name: &str, cx: &Context<Self>) -> Div {
        let (t, a, b) = (theme(cx), name.to_string(), name.to_string());
        div().flex().items_center()
            .child(ui::word("give", "交给她", t.accent).occlude().text_size(px(13.)).on_click(cx.listener(move |p, _, window, cx| { cx.stop_propagation(); p.shut(window, cx); let t = format!("关于待办“{a}”："); p.store.update(cx, |_, cx| cx.emit(Did::Type(t))) })))
            .child(ui::word("bell", "提醒我", t.accent).occlude().text_size(px(13.)).on_click(cx.listener(move |p, _, window, cx| { cx.stop_propagation(); p.shut(window, cx); p.show_plans(Some(b.clone()), window, cx) })))
    }
    /// i 是第几张；going：0 平常，1 刚勾上，2 正滑出去
    #[allow(clippy::too_many_arguments)]
    fn card(&self, i: usize, x: &Todo, going: u8, (y, h): (f32, f32), wide: f32, today: i64, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let picked = going == 0 && self.deck.picked.as_ref() == Some(&x.id);
        let (due, k) = due_text(x, today);
        let hue = match k { 3 | 2 => t.red, 1 => t.amber, _ => t.soft };
        let small = |s: &str, most: usize| div().w_full().pt(px(6.)).text_size(px(12.5)).line_height(px(18.)).text_color(t.soft).child(div().line_clamp(most).text_ellipsis().child(s.to_string()));
        let words = div().flex_1().min_w_0().flex().flex_col().text_size(px(13.5)).line_height(px(19.))
            .child(div().w_full().when(!picked, |d| d.line_clamp(3).text_ellipsis()).when(going > 0, |d| d.line_through().text_color(t.soft)).child(x.text.clone()))
            .when(!due.is_empty(), |d| d.child(div().h(px(19.)).pt(px(1.)).truncate().text_size(px(12.)).text_color(hue).when(k >= 2, |d| d.font_weight(FontWeight::MEDIUM)).child(due.clone())))
            .when(picked, |d| d.when(!x.from.is_empty(), |d| d.child(small(&x.from, 2))).when(!x.quote.is_empty(), |d| d.child(small(&x.quote, 5)))
                .child(self.acts(&x.text, cx).h(px(36.)).pt(px(6.)).ml(px(-8.))));
        let id2 = x.id.clone();
        let label = if due.is_empty() { x.text.clone() } else { format!("{}，{due}", x.text) };
        let face = div().id(SharedString::from(format!("card{}", if x.id.is_empty() { &x.text } else { &x.id }))).absolute().rounded(px(13.)).bg(t.card).border_1().border_color(if picked { t.accent.opacity(0.6) } else { t.line }).shadow_sm().overflow_hidden()
            .when(going == 0, |d| d.hover(move |s| s.border_color(t.accent.opacity(0.6))).child(ui::under("open", label).aria_expanded(picked)
                .on_click(cx.listener(move |p, _, _, cx| { p.deck.picked = if picked { None } else { Some(id2.clone()) }; cx.notify() }))))
            .child(div().w_full().px(px(11.)).pt(px(9.)).flex().gap(px(4.)).child(self.tick(i, x, going, k, cx).ml(px(-5.)).mt(px(-4.))).child(words));
        // 每张卡的弹簧各记各的，名字里要带上是哪张
        let own = |k: &str| SharedString::from(format!("{k}:{}", if x.id.is_empty() { &x.text } else { &x.id }));
        let spring = |to: f32| SpringAnimation::new(bouncy()).to(to).with_epsilon(0.4);
        face.with_spring(own("y"), spring(y).from(y + 16.), |d, y| d.top(px(y)))
            .with_spring(own("h"), spring(h), |d, h| d.map_element(|d| d.h(px(h.max(0.)))))
            // 做完的往右滑出去
            .with_spring(own("x"), spring(if going == 2 { wide + 30. } else { 0. }), move |d, x| d.map_element(|d| d.map_element(|d| d.left(px(x)).w(px(wide)))))
            .with_spring(own("o"), SpringAnimation::new(SpringConfig::new(260., 34., 1.)).to(if going == 2 { 0f32 } else { 1. }).from(0.).with_epsilon(0.01), |d, o| d.map_element(|d| d.map_element(|d| d.map_element(|d| d.opacity(o.clamp(0., 1.))))))
            .into_any_element()
    }
}
/// 圆圈；勾上后填满，里面是一个勾
fn ring(on: u8, c: Hsla, t: &Theme) -> impl IntoElement + use<> {
    let on2 = on > 0; let white = if on2 { t.card } else { c };
    div().flex_none().size(px(17.)).rounded_full().border_color(c).flex().items_center().justify_center().map(|d| if on2 { d.bg(c).child(icon(Icon::Tick, 11., white)) } else { d.border(px(1.6)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[core::prelude::v1::test]
    fn finds_words() {
        assert_eq!(marks("看 Teams 和 teams 群", "TEAMS"), [4..9, 14..19]);
        assert_eq!(marks("脑电信号", "电信 信号"), [3..12]); // 挨着的合在一起
        assert!(marks("abc", "x").is_empty() && marks("İx", "x").len() <= 1);
    }
    #[core::prelude::v1::test]
    fn stacks() {
        let (l, h) = places(&[50., 70.]); assert_eq!((l[1], h), ((57., 70.), 127.));
        assert_eq!((places(&[]).1, places(&[50.]).1), (0., 50.));
    }
    #[core::prelude::v1::test]
    fn says_due() {
        let d = day::days(2026, 12, 25);
        let x = |due: &str| Todo { due: due.into(), day: d, ..Default::default() };
        assert_eq!(due_text(&x("今晚 23:59"), d), ("今天 23:59".into(), 2));
        assert_eq!(due_text(&x("今晚 23:59"), d + 1), ("过了：12月25日（周五） 23:59".into(), 3));
        assert_eq!(due_text(&x("明天中午"), d), ("明天".into(), 1));
        assert_eq!(due_text(&x("2027-01-05"), d), ("1月5日（周二）".into(), 0));
        assert_eq!((due_text(&x("尽快"), d), due_text(&x(""), d)), (("尽快".into(), 0), (String::new(), 0)));
    }
}
