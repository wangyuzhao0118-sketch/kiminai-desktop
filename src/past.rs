//! 回头看：左栏的月历和收藏，右边的“某一天”和“收藏”两页。只读，不会切换她正开着的那一段。
use crate::{chat::{Page, Row, make, sign, texts}, day, rich::Rich, store::Item, theme::theme, ui::{self, Icon, icon}, work::{Kind, Tab}};
use gpui::{prelude::*, *};
use serde_json::Value;
use std::{collections::HashMap, time::Duration};

pub type Spot = (String, i64);
/// 一段对话（或一条收藏）的开头；day 有值就是收藏页里的，点了去那天
#[derive(Clone, Debug, PartialEq)]
pub struct Head { pub conv: String, pub title: String, pub gone: bool, pub at: f64, pub day: Option<i64>, pub id: i64 }
pub enum Line { Head(Head), Msg(Row, Spot, bool, f64) }
#[derive(Clone, Debug, PartialEq)]
pub enum Want { Head(Head), Msg(Item, Spot, bool) }
#[derive(PartialEq)]
enum State { Wait, Bad(String), Ready }
pub struct Past { day: Option<i64>, lines: Vec<Line>, had: Vec<Want>, pub list: ListState, near: (Option<i64>, Option<i64>), state: State, aim: Option<Spot>, flash: Option<Spot> }
impl Past {
    fn new(day: Option<i64>, aim: Option<Spot>) -> Self { Past { day, lines: vec![], had: vec![], list: ListState::new(0, ListAlignment::Top, px(500.)), near: (None, None), state: State::Wait, aim, flash: None } }
    pub fn texts(&self) -> Vec<(&'static str, Entity<Rich>)> { self.lines.iter().flat_map(|l| match l { Line::Msg(r, ..) => texts(r), _ => vec![] }).collect() }
}
///服务端给的一天或收藏，拆成一行一行
pub fn read(owner: crate::Agent, v: &Value, stars: bool) -> Vec<Want> {
    let mut out = vec![];
    if stars {
        for x in crate::store::list(&v["items"], |x| x.clone()) {
            let (i, conv) = (crate::store::item(owner, &x), crate::store::s(&x["conv"]));
            let gone = x["gone"].as_bool().unwrap_or(false);
            out.push(Want::Head(Head { conv: conv.clone(), title: crate::store::s(&x["title"]), gone, at: i.at, day: day::split(&crate::store::s(&x["day"])).0, id: i.id }));
            let id = i.id; out.push(Want::Msg(i, (conv, id), gone));
        }
    } else {
        for p in crate::store::list(&v["parts"], |p| p.clone()) {
            let (conv, gone, l) = (crate::store::s(&p["conv"]), p["gone"].as_bool().unwrap_or(false), crate::store::list(&p["items"], |v| crate::store::item(owner,v)));
            out.push(Want::Head(Head { conv: conv.clone(), title: crate::store::s(&p["title"]), gone, at: l.first().map_or(0., |i| i.at), day: None, id: 0 }));
            out.extend(l.into_iter().map(|i| { let id = i.id; Want::Msg(i, (conv.clone(), id), gone) }));
        }
    }
    out
}
/// 这个月的格子：前面空几格（周一开头），一共几天，1 号是第几天
pub fn month(y: i64, m: i64) -> (i64, i64, i64) { let a = day::days(y, m, 1); let b = if m == 12 { day::days(y + 1, 1, 1) } else { day::days(y, m + 1, 1) }; ((a + 3).rem_euclid(7), b - a, a) }
fn step(y: i64, m: i64, k: i64) -> (i64, i64) { let n = y * 12 + m - 1 + k; (n.div_euclid(12), n.rem_euclid(12) + 1) }
fn title(n: i64) -> String { let today = day::local(day::now()).0; let w = day::near(n, today); let (y, ..) = day::date(n); if !w.is_empty() { format!("{w} {}", day::day_text(n)) } else if y != day::date(today).0 { format!("{y}年{}", day::day_text(n)) } else { day::day_text(n) } }
fn clock(at: f64) -> String { let m = day::local(at).1; format!("{:02}:{:02}", m / 60, m % 60) }

impl Page {
    fn past(&mut self, key: &str) -> Option<&mut Past> { self.work.tabs.iter_mut().find(|t| t.key == key).and_then(|t| if let Kind::Past(p) = &mut t.kind { Some(p) } else { None }) }
    /// 打开某一天；aim 是要直接翻到的那一条
    pub fn show_day(&mut self, n: i64, aim: Option<Spot>, cx: &mut Context<Self>) {
        self.tray.pick = None; self.unlight(cx);
        if !self.work.go("day") { self.work.put(Tab { key: "day".into(), name: String::new(), kind: Kind::Past(Past::new(Some(n), None)), file: None }) }
        if let Some(t) = self.work.tabs.iter_mut().find(|t| t.key == "day") { t.name = title(n); if let Kind::Past(p) = &mut t.kind { if p.day == Some(n) { p.aim = aim } else { *p = Past::new(Some(n), aim) } } }
        self.aim("day", cx); self.load_past("day", cx); cx.notify()
    }
    pub fn show_stars(&mut self, cx: &mut Context<Self>) {
        self.tray.pick = None; self.unlight(cx);
        if !self.work.go("stars") { self.work.put(Tab { key: "stars".into(), name: "收藏".into(), kind: Kind::Past(Past::new(None, None)), file: None }) }
        self.load_past("stars", cx); cx.notify()
    }
    pub fn load_past(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let owner = self.owner;
        let Some(day) = self.past(key).map(|p| p.day) else { return };
        let path = day.map_or("/v1/stars".to_string(), |n| format!("/v1/day?day={}", day::join(Some(n), None)));
        let ask = self.store.read(cx).get(path);
        cx.spawn(async move |me, cx| {
            let r = ask.await;
            me.update(cx, |page, cx| {
                let Some(p) = page.past(key).filter(|p| p.day == day) else { return }; // 已经翻到别的一天了
                match r {
                    Err(e) => if p.state != State::Ready { p.state = State::Bad(e.text) },
                    Ok(v) => { let n = |k: &str| v[k].as_str().and_then(|s| day::split(s).0); p.near = (n("prev"), n("next")); p.state = State::Ready; let mut want = read(owner, &v, day.is_none());
                        // 别的设备上收藏的，这里也跟着亮
                        let on: Vec<Spot> = want.iter().filter_map(|w| if let Want::Msg(i, s, _) = w { (day.is_none() || i.star).then(|| s.clone()) } else { None }).collect();
                        page.store.update(cx, |s, _| if let Some(l) = &mut s.stars { if day.is_none() { l.clear() } else { for w in &want { if let Want::Msg(_, x, _) = w { l.remove(x); } } } l.extend(on) });
                        for w in &mut want { if let Want::Msg(i, ..) = w { i.star = false } } // 星另外记，免得点一下星整页重排
                        page.fill(key, want, cx); page.aim(key, cx) }
                }
                cx.notify()
            }).ok();
        }).detach();
    }
    /// 只换有变化的那一段，别的位置不动
    fn fill(&mut self, key: &str, want: Vec<Want>, cx: &mut Context<Self>) {
        let owner = self.owner;
        self.store.update(cx, |s, cx| for w in &want { if let Want::Msg(i, (conv, _), _) = w { if i.role == "me" { s.past.entry(conv.clone()).or_default().insert(i.id, i.text.clone()); } for f in i.files.iter().filter(|f| f.image && f.size.is_some()) { s.picture(f, cx) } } });
        let Some(p) = self.past(key) else { return };
        let head = p.had.iter().zip(&want).take_while(|(a, b)| a == b).count();
        let old = p.lines.len() - head;
        if old == 0 && want.len() == head { return; }
        p.lines.truncate(head);
        let new: Vec<Line> = want[head..].iter().map(|w| match w {
            Want::Head(h) => Line::Head(h.clone()),
            Want::Msg(i, spot, gone) => Line::Msg(Row { key: format!("{key}:{}:{}", spot.0, i.id), hash: sign(i, false), at: i.at, body: make(owner, i.clone(), false, &Some(spot.0.clone()), None, cx) }, spot.clone(), *gone, i.at),
        }).collect();
        if let Some(p) = self.past(key) { let n = new.len(); p.lines.extend(new); p.had = want; p.list.splice(head..head + old, n) }
    }
    /// 翻到要找的那一条，亮一下
    fn aim(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let Some(p) = self.past(key).filter(|p| p.state == State::Ready) else { return };
        let Some(a) = p.aim.take() else { return };
        let Some(k) = p.lines.iter().position(|l| matches!(l, Line::Msg(_, s, ..) if *s == a)) else { return self.store.update(cx, |s, cx| s.tell("那一条已经不在了", cx)) };
        // 连同问的那句一起露出来，看得懂前后
        let ask = (0..=k).rev().find(|j| match &p.lines[*j] { Line::Head(_) => true, Line::Msg(r, ..) => r.body.mine() }).unwrap_or(k);
        let top = if ask > 0 && matches!(p.lines[ask - 1], Line::Head(_)) { ask - 1 } else { ask };
        p.list.scroll_to(ListOffset { item_ix: top, offset_in_item: px(0.) }); p.flash = Some(a.clone());
        cx.spawn(async move |me, cx| { cx.background_executor().timer(Duration::from_millis(2200)).await; me.update(cx, |page, cx| if let Some(p) = page.past(key).filter(|p| p.flash.as_ref() == Some(&a)) { p.flash = None; cx.notify() }).ok(); }).detach()
    }
    /// 她说完了、收藏变了：右边开着的跟着更新
    pub fn renew_past(&mut self, cx: &mut Context<Self>) {
        self.load_past("day", cx);
        // 刚去掉的收藏先留在这一页，点错了还能点回来
        let more = { let s = self.store.read(cx); s.stars.as_ref().is_some_and(|l| self.work.tabs.iter().any(|t| matches!(&t.kind, Kind::Past(p) if t.key == "stars" && l.iter().any(|x| !p.had.iter().any(|w| matches!(w, Want::Msg(_, y, _) if x == y)))))) };
        if more { self.load_past("stars", cx) }
    }
    /// 一条消息右边的星；没收藏的，鼠标放上去才出现
    pub fn star(&self, spot: Spot, gone: bool, top: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = theme(cx);
        let on = self.store.read(cx).stars.as_ref()?.contains(&spot);
        Some(div().id("star").role(Role::Button).aria_label(if on { "去掉收藏" } else { "收藏这一条" }).absolute().top(px(top)).right(px(-24.)).size(px(24.)).rounded(px(7.)).flex().items_center().justify_center().cursor_pointer().hover(move |s| s.bg(t.tint()).opacity(1.))
            .when(!on, |d| d.opacity(0.).group_hover("line", |s| s.opacity(1.)))
            .on_click(cx.listener(move |p, _, _, cx| {
                cx.stop_propagation();
                if on && gone && p.sure.as_ref() != Some(&spot) { p.sure = Some(spot.clone()); return p.store.update(cx, |s, cx| s.tell("那段对话已经删了，去掉收藏就找不回来。确定的话再点一次", cx)); }
                p.sure = None; let x = spot.clone(); p.store.update(cx, |s, cx| s.star(x, !on, cx))
            })).child(icon(if on { Icon::Starred } else { Icon::Star }, 15., if on { t.amber } else { t.soft })).into_any_element())
    }
    pub fn past_body(&self, p: &Past, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let quiet = |s: &str| div().size_full().px(px(40.)).flex().items_center().justify_center().text_center().text_color(t.soft).child(s.to_string()).into_any_element();
        match &p.state {
            State::Wait => quiet("正在取…"), State::Bad(e) => quiet(e),
            _ if p.lines.is_empty() => quiet(if p.day.is_some() { "这一天没有聊过" } else { "还没有收藏。鼠标放到一条消息上，点右边的星就能收藏" }),
            _ => list(p.list.clone(), cx.processor(|p, k, window, cx| p.past_row(k, window, cx))).size_full().into_any_element(),
        }
    }
    fn past_row(&mut self, k: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let Some(Kind::Past(p)) = self.work.tabs.get(self.work.at).map(|t| &t.kind) else { return div().into_any_element() };
        let wrap = |d: Div| div().w_full().px(px(30.)).child(d.w_full().max_w(px(740.)).mx_auto());
        match p.lines.get(k) {
            Some(Line::Head(h)) => {
                let now = self.store.read(cx).conv.as_ref() == Some(&h.conv);
                let (conv, id) = (h.conv.clone(), h.id);
                let act = match h.day {
                    Some(n) => Some(ui::word(SharedString::from(format!("go{k}")), "看那天", t.accent).on_click(cx.listener(move |p, _, _, cx| p.show_day(n, Some((conv.clone(), id)), cx)))),
                    None if h.gone || now => None,
                    None => Some(ui::word(SharedString::from(format!("go{k}")), "回到这一段", t.accent).on_click(cx.listener(move |p, _, window, cx| { if p.work.cover { p.work.hidden = true } window.focus(&p.input.focus_handle(cx), cx); let c = conv.clone(); p.store.update(cx, |s, cx| s.open(Some(c), cx)) }))),
                };
                let when = h.day.map_or_else(|| clock(h.at), title);
                let note = if h.gone { "对话已经删了" } else if now && h.day.is_none() { "就是现在这一段" } else { "" };
                wrap(div().pt(px(if k == 0 { 16. } else { 14. })).pb(px(12.)).child(div().w_full().min_h(px(36.)).when(k > 0, |d| d.border_t_1().border_color(t.line).pt(px(14.))).flex().items_center().gap(px(9.)).text_size(px(13.)).text_color(t.soft)
                    .child(div().flex_none().child(when)).child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).text_color(t.text).child(h.title.clone()))
                    .when(!note.is_empty(), |d| d.child(div().flex_none().text_size(px(12.5)).child(note))).children(act))).into_any_element()
            }
            Some(Line::Msg(r, spot, gone, at)) => {
                let lit = p.flash.as_ref() == Some(spot);
                let mine = p.day.is_some() && r.body.mine() && !matches!(p.lines.get(k.wrapping_sub(1)), Some(Line::Head(_))); // 开头那行已经写了时间
                let star = matches!(&r.body, b if b.can_star()).then(|| self.star(spot.clone(), *gone, if mine { 26. } else if r.body.mine() { 8. } else { 0. }, cx)).flatten();
                div().id(SharedString::from(r.key.clone())).group("line").w_full().px(px(30.)).child(div().relative().w_full().max_w(px(740.)).mx_auto().pb(px(16.)).when(lit, |d| d.child(div().absolute().top(px(-8.)).bottom(px(8.)).left(px(-12.)).right(px(-12.)).rounded(px(14.)).bg(t.tint()))).child(div().relative().w_full()
                    .when(mine, |d| d.child(div().w_full().pb(px(4.)).text_right().text_size(px(11.5)).text_color(t.soft).child(clock(*at)))).child(self.look(r, true, window, cx))).children(star)).into_any_element()
            }
            None => div().into_any_element(),
        }
    }
    /// 某一天那页底下：前一天、后一天（只在聊过的日子里翻）
    pub fn past_foot(&self, p: &Past, cx: &mut Context<Self>) -> Option<Div> {
        let t = theme(cx);
        p.day?;
        let go = |id: &'static str, n: Option<i64>, back: bool, cx: &mut Context<Self>| n.map(|n| ui::word(id, if back { format!("‹ {}", title(n)) } else { format!("{} ›", title(n)) }, t.accent).on_click(cx.listener(move |p, _, _, cx| p.show_day(n, None, cx))));
        let (a, b) = (go("prev", p.near.0, true, cx), go("next", p.near.1, false, cx));
        (a.is_some() || b.is_some()).then(|| div().flex_none().h(px(44.)).px(px(12.)).border_t_1().border_color(t.line).flex().items_center().justify_between().child(div().children(a)).child(div().children(b)))
    }
    /// 左栏的月历。有聊天的日子才能点
    pub fn calendar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = theme(cx);
        let s = self.store.read(cx);
        let days = s.days.clone()?;
        if s.kept("side:days") != Some("1") { return None; } // 收起来的话下次打开也收着
        let today = day::local(day::now()).0;
        let shown = self.work.tabs.get(self.work.at).filter(|_| self.work.open()).and_then(|t| if let Kind::Past(p) = &t.kind { Some(p.day) } else { None });
        let (y0, m0, _) = day::date(today);
        let (y, m) = self.month.unwrap_or((y0, m0));
        let (blank, count, first) = month(y, m);
        let (back, on) = (days.keys().next().is_some_and(|d| *d < first), (y, m) < (y0, m0));
        let turn = |id: &'static str, name: &'static str, k: Icon, ok: bool, by: i64, cx: &mut Context<Self>| div().id(id).role(Role::Button).aria_label(name).flex_none().size(px(26.)).rounded(px(8.)).flex().items_center().justify_center().map(|d| if ok { d.cursor_pointer().hover(move |s| s.bg(t.tint())).on_click(cx.listener(move |p, _, _, cx| { p.month = Some(step(y, m, by)); cx.notify() })) } else { d.opacity(0.25) }).child(icon(k, 13., t.soft));
        let cell = || div().flex_none().w(px(30.)).h(px(30.)).flex().flex_col().items_center().justify_center();
        let grid = div().flex_none().w_full().pt(px(2.)).pb(px(6.)).flex().flex_col().items_center().text_size(px(12.5))
            .child(div().w(px(210.)).flex().items_center().child(turn("last", "上个月", Icon::Left, back, -1, cx)).child(div().flex_1().text_center().text_size(px(13.)).child(format!("{y}年{m}月"))).child(turn("next", "下个月", Icon::Right, on, 1, cx)))
            .child(div().w(px(210.)).flex().text_size(px(11.)).text_color(t.soft).children("一二三四五六日".chars().map(|c| cell().h(px(22.)).child(c.to_string()))))
            .child(div().w(px(210.)).flex().flex_wrap().children((0..blank).map(|_| cell().into_any_element())).children((0..count).map(|i| {
                let n = first + i; let has = days.get(&n).copied();
                let (is, open) = (n == today, shown == Some(Some(n)));
                let c = cell().rounded(px(9.)).when(is, |d| d.font_weight(FontWeight::BOLD)).line_height(px(16.));
                let Some(k) = has else { return c.text_color(if is { t.accent } else { t.soft.opacity(0.5) }).child((i + 1).to_string()).child(div().size(px(4.))).into_any_element() };
                c.id(SharedString::from(format!("d{n}"))).role(Role::Button).aria_label(format!("{}，说了 {k} 句", day::day_text(n))).aria_selected(open).cursor_pointer()
                    .map(|d| if open { d.bg(t.accent).text_color(t.on) } else { d.hover(move |s| s.bg(t.tint())).when(is, |d| d.text_color(t.accent)) })
                    .on_click(cx.listener(move |p, _, window, cx| { p.shut(window, cx); p.show_day(n, None, cx) }))
                    .child((i + 1).to_string()).child(div().size(px(4.)).rounded_full().bg(if open { t.on } else { t.accent })).into_any_element()
            })));
        Some(grid)
    }
}
/// 聊天里换了一天时，中间写一下日期；最早那条是今天的就不写
pub fn split_days(items: &[Item], today: i64) -> HashMap<i64, String> {
    let (mut now, mut out) = (None, HashMap::new());
    for i in items { if i.at > 0. && (now.is_none() || i.role == "me" || i.role == "task") { let d = day::local(i.at).0; if now != Some(d) { if now.is_some() || d != today { out.insert(i.id, title(d)); } now = Some(d) } } }
    out
}
impl crate::chat::Body {
    fn can_star(&self) -> bool { use crate::chat::Body::*; matches!(self, Mine(..) | Hers(..) | Files(_)) }
    fn mine(&self) -> bool { matches!(self, crate::chat::Body::Mine(..)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[core::prelude::v1::test]
    fn months() {
        assert_eq!(month(2026, 12), (1, 31, day::days(2026, 12, 1))); // 2026-12-01 是周二
        assert_eq!((month(2027, 2).0, month(2027, 2).1, month(2028, 2).1), (0, 28, 29));
        assert_eq!((step(2026, 12, 1), step(2026, 1, -1), step(2026, 5, 1)), ((2027, 1), (2025, 12), (2026, 6)));
    }
    #[core::prelude::v1::test]
    fn reads() {
        let i = json!({"id": 7, "role": "her", "text": "早", "at": 5.0});
        let l = read(crate::Agent::Kimi, &json!({"parts": [{"conv": "a", "title": "甲", "items": [i]}, {"conv": "b", "title": "乙", "gone": true, "items": []}]}), false);
        assert!(l.len() == 3 && matches!(&l[1], Want::Msg(x, (c, 7), false) if c == "a" && x.text == "早") && matches!(&l[2], Want::Head(h) if h.gone && h.day.is_none()));
        let l = read(crate::Agent::Kimi, &json!({"items": [{"id": 7, "conv": "a", "title": "甲", "role": "me", "text": "x", "day": "2026-12-25", "at": 1}]}), true);
        assert!(l.len() == 2 && matches!(&l[0], Want::Head(h) if h.day == Some(day::days(2026, 12, 25)) && h.id == 7));
        assert!(read(crate::Agent::Kimi, &json!({}), true).is_empty() && read(crate::Agent::Kimi, &Value::Null, false).is_empty());
    }
    #[core::prelude::v1::test]
    fn splits() {
        let today = day::local(day::now()).0; let t = day::now() - 3. * 86400.;
        let i = |id, role: &str, at| Item { id, role: role.into(), at, ..Default::default() };
        let m = split_days(&[i(1, "me", t), i(2, "her", t + 86400.), i(3, "me", t + 86401.), i(4, "her", day::now()), i(5, "me", day::now())], today);
        let mut k: Vec<_> = m.keys().copied().collect(); k.sort(); assert_eq!(k, [1, 3, 5]); // 跨过半夜的回答不拆开
        assert!(split_days(&[i(1, "me", day::now())], today).is_empty());
    }
}
