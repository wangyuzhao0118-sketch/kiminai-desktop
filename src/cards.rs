//! 点一点就能用的卡片：选项、清单、多选、图表、资料卡、流程、分支、时间。点卡片只是替你说一句话。
use crate::{day, forms, md::{self, Block, PICKED, SETTLED, flat, wide}, plot, rich::{Rich, Tone}, store::{Did, Reply, ticked, ticks_text}, theme::theme, ui::{self, Icon, icon}};
use gpui::{prelude::*, *};
use std::collections::HashMap;

#[derive(Clone)]
pub enum View { Agenda(Entity<crate::agenda::Agenda>), Plot(Entity<forms::Plotter>), Draft(Entity<forms::Draft>), Card(Entity<Card>), Raw(Entity<Rich>) }
impl View {
    pub fn any(&self) -> AnyView { match self { View::Agenda(e) => e.clone().into(), View::Plot(e) => e.clone().into(), View::Draft(e) => e.clone().into(), View::Card(e) => e.clone().into(), View::Raw(e) => e.clone().into() } }
    /// 放到右边时画大一点
    pub fn big(&self, on: bool, cx: &mut App) { match self { View::Agenda(e) => e.update(cx, |e, cx| { e.big = on; cx.notify() }), View::Plot(e) => e.update(cx, |e, cx| { e.big = on; cx.notify() }), View::Draft(e) => e.update(cx, |e, cx| { e.big = on; cx.notify() }), View::Card(e) => e.update(cx, |e, cx| { e.big = on; cx.notify() }), View::Raw(_) => {} } }
}
pub fn make(b: Block, r: Reply, cx: &mut App) -> View {
    match b.kind {
        "函数" => match plot::plot_of(&b.rows[0][0]) { Some(p) => View::Plot(cx.new(|cx| forms::Plotter::new(r.owner, p, b.text, cx))), None => View::Raw(cx.new(|cx| Rich::new(&b.rows[0][0], 13.5, false, cx).mono())) },
        "日程" => View::Agenda(cx.new(|cx| crate::agenda::Agenda::new(b, r, cx))),
        "草稿" => View::Draft(cx.new(|cx| forms::Draft::new(b, r, cx))),
        _ => View::Card(cx.new(|_| Card { b, r, progress: Default::default(), at: 0, turn: [0.; 3], texts: HashMap::new(), big: false })),
    }
}
/// at：看着的那一步、那一根；turn：滚轮攒下的距离
pub struct Card { progress: std::rc::Rc<std::cell::RefCell<crate::inline::Progress>>, pub big: bool, b: Block, r: Reply, at: usize, turn: [f32; 3], texts: HashMap<String, Entity<Rich>> }
type C<'a> = Context<'a, Card>;

impl Card {
    /// 一段字只排一次，用内容加样子当名字
    fn text(&mut self, s: &str, size: f32, k: &str, f: impl FnOnce(Rich) -> Rich, cx: &mut C) -> Entity<Rich> { self.texts.entry(format!("{k}{size}\n{s}")).or_insert_with(|| cx.new(|cx| f(Rich::new(s, size, true, cx)))).clone() }
    fn sheet(&self, cx: &App) -> Div { ui::sheet(cx).when(self.big, |d| d.max_w(px(860.))) }
    fn key(&self, k: &str) -> String { format!("{}:{k}", self.r.id) }
    fn head(&self) -> Div { div().text_size(px(15.)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD) }
    fn fresh(&self, cx: &App) -> bool { self.r.after(self.r.owner.store(cx).read(cx)).is_empty() }

    fn options(&mut self, cx: &mut C) -> AnyElement {
        let t = theme(cx);
        let s = self.r.owner.store(cx); let s = s.read(cx);
        let after = self.r.after(s);
        let pick = after.first().filter(|a| self.r.owns(s, a)).and_then(|a| self.b.rows.iter().position(|o| flat(&o[0]) == flat(a)));
        let open = after.is_empty();
        let mut d = div().w_full().max_w(px(560.)).flex().flex_col().gap(px(8.)).when(!self.b.text.is_empty(), |d| d.child(self.head().child(self.b.text.clone())));
        for (i, o) in self.b.rows.clone().into_iter().enumerate() {
            let on = pick == Some(i);
            let (a, b) = (self.text(&o[0], 15.5, "b", |r| r.bold().still(), cx), self.text(&o[1], 13.5, "s", |r| r.tone(Tone::Soft).still(), cx));
            d = d.child(div().id(i).role(Role::Button).aria_label(o[0].clone()).aria_selected(on).px(px(16.)).py(px(10.)).rounded(px(14.)).border_1().border_color(if on { t.accent } else { t.edge }).bg(if on { t.tint() } else { t.card }).flex().items_center().gap(px(12.))
                .when(!open && !on, |d| d.opacity(0.5))
                .when(open, |d| d.cursor_pointer().hover(move |s| s.border_color(t.accent)).on_click(cx.listener(move |c, _, _, cx| if c.fresh(cx) { c.r.submit(&c.b.rows[i][0], cx) })))
                .child(div().flex_1().min_w_0().flex().flex_col().child(a).when(!o[1].is_empty(), |d| d.child(b)))
                .when(on, |d| d.child(icon(Icon::Tick, 18., t.accent))));
        }
        d.into_any_element()
    }

    /// 清单和多选长得差不多：清单随时能勾，多选勾完说一次
    fn ticks(&mut self, cx: &mut C) -> AnyElement {
        let t = theme(cx);
        let many = self.b.kind == "多选";
        let s = self.r.owner.store(cx); let s = s.read(cx);
        let after = self.r.after(s);
        let k = self.key(if many { "m" } else { "c" });
        let mine = ticked(&self.b.rows, s.kept(&k));
        let open = !many || after.is_empty();
        let names = |on: &[bool]| self.b.rows.iter().zip(on).filter(|x| *x.1).map(|x| flat(&x.0[0])).collect::<Vec<_>>();
        let chosen: Option<Vec<String>> = after.first().filter(|_| many).filter(|a| self.r.owns(s, a)).and_then(|a| flat(a).strip_prefix(PICKED).map(|p| { let n = names(&mine); if p == n.join("；") { n } else { p.split('；').map(String::from).collect() } }));
        let on: Vec<bool> = if open { mine } else { self.b.rows.iter().map(|r| chosen.as_ref().is_some_and(|c| c.contains(&flat(&r[0])))).collect() };
        let (n, all) = (on.iter().filter(|x| **x).count(), on.len());
        let title = if self.b.text.is_empty() { if many { "选几个" } else { "清单" }.into() } else { self.b.text.clone() };
        let state = if !many { format!("做完 {n} / {all}") } else if chosen.is_none() { "没有选".into() } else { format!("选了 {n} 个") };
        let mut d = self.sheet(cx).py(px(6.)).child(div().px(px(17.)).min_h(px(40.)).flex().items_center().gap(px(12.)).child(self.head().flex_1().min_w_0().child(title))
            .map(|d| if many && open { if all > 2 { d.child(ui::word("all", if n == all { "全不选" } else { "全选" }, t.accent).mr(px(-8.)).on_click(cx.listener(move |c, _, _, cx| c.tick(vec![n < all; all], cx)))) } else { d } } else { d.child(div().text_color(t.soft).text_size(px(14.)).child(state)) }));
        if !many { d = d.child(div().mx(px(17.)).mt(px(2.)).mb(px(10.)).h(px(5.)).rounded_full().bg(t.line).child(div().h_full().rounded_full().bg(t.accent).w(relative(n as f32 / all as f32)))) }
        for (i, x) in self.b.rows.clone().into_iter().enumerate() {
            let y = on[i];
            let faded = y && !many;
            let (a, b) = (self.text(&x[0], 15.5, if faded { "s" } else { "t" }, |r| r.tone(if faded { Tone::Soft } else { Tone::Text }).still(), cx), self.text(&x[1], 13.5, "s", |r| r.tone(Tone::Soft).still(), cx));
            let now = on.clone();
            d = d.child(ui::rule(cx)).child(div().id(i).role(Role::CheckBox).aria_label(x[0].clone()).aria_toggled(if y { accesskit::Toggled::True } else { accesskit::Toggled::False }).px(px(17.)).py(px(9.)).flex().gap(px(13.))
                .when(!open && !y, |d| d.opacity(0.5))
                .when(open, |d| d.cursor_pointer().hover(move |s| s.bg(t.accent.opacity(0.05))).on_click(cx.listener(move |c, _, _, cx| { let mut l = now.clone(); l[i] = !y; c.tick(l, cx) })))
                .child(div().flex_none().mt(px(2.)).size(px(22.)).flex().items_center().justify_center().border_2().border_color(if y { t.accent } else { t.edge }).map(|d| if many { d.rounded(px(7.)) } else { d.rounded_full() }).when(y, |d| d.bg(t.accent).child(icon(Icon::Tick, 13., t.on))))
                .child(div().flex_1().min_w_0().flex().flex_col().child(a).when(!x[1].is_empty(), |d| d.child(b))));
        }
        let go = if many { open } else { after.is_empty() && n < all };
        let label = if !many { "提醒我剩下的".to_string() } else if n == 0 { "先勾几个".into() } else { format!("就这 {n} 个") };
        let ready = !many || n > 0;
        div().w_full().flex().flex_col().gap(px(10.)).child(d).when(go, |w| w.child(div().flex().child(ui::button("go", label, true, ready, cx).when(ready, |b| b.on_click(cx.listener(move |c, _, _, cx| if c.fresh(cx) {
            let l: Vec<&str> = c.b.rows.iter().zip(&on).filter(|x| *x.1 == many).map(|x| x.0[0].as_str()).collect();
            if many { c.r.submit(&format!("{PICKED}{}", l.join("；")), cx) } else { let say = format!("提醒我剩下的：{}", l.join("、")); c.r.owner.store(cx).update(cx, |s, cx| s.send(&say, cx)) }
        })))))).into_any_element()
    }
    fn tick(&mut self, on: Vec<bool>, cx: &mut C) { let (k, v) = (self.key(if self.b.kind == "多选" { "m" } else { "c" }), ticks_text(&self.b.rows, &on)); self.r.owner.store(cx).update(cx, |s, cx| s.keep(&k, Some(v), cx)); cx.notify() }

    /// 名字放得下就画竖的，鼠标移到哪根看哪根；名字长就画横的，数直接写在后面
    fn chart(&mut self, cx: &mut C) -> AnyElement {
        let t = theme(cx);
        let nums: Vec<f32> = self.b.rows.iter().map(|r| r[2].parse().unwrap_or(0.)).collect();
        let (n, top) = (nums.len(), nums.iter().copied().fold(0., f32::max));
        let room = ui::inner(self.big).min(if self.big { 860. } else { 560. }) - 34.;
        let need = self.b.rows.iter().map(|r| wide(&r[0])).fold(0., f32::max) * 13.5 + 6.;
        let every = (need / (room / n as f32)).ceil().max(1.) as usize;
        let soft = t.ink(0).opacity(0.45);
        let mut d = self.sheet(cx).px(px(17.)).pt(px(13.)).pb(px(10.)).flex().flex_col().gap(px(6.)).when(!self.b.text.is_empty(), |d| d.child(self.head().child(self.b.text.clone())));
        if every > 1 && n <= 12 {
            for (r, v) in self.b.rows.iter().zip(&nums) {
                d = d.child(div().py(px(3.)).flex().flex_col().gap(px(4.)).child(div().flex().gap(px(12.)).text_size(px(14.5)).line_height(px(21.)).child(div().flex_1().min_w_0().child(r[0].clone())).child(div().font_weight(FontWeight::SEMIBOLD).child(r[1].clone())))
                    .child(div().h(px(10.)).w(relative(v / top)).rounded_r(px(4.)).bg(if *v == top { t.ink(0) } else { soft })));
            }
            return d.into_any_element();
        }
        let at = if self.at > 0 { (self.at - 1).min(n - 1) } else { nums.iter().position(|v| *v == top).unwrap_or(0) }; // at 从 1 数，0 是还没看过
        let r = &self.b.rows[at];
        let bars = nums.iter().enumerate().map(|(i, v)| div().id(i).flex_1().h_full().flex().items_end().justify_center().aria_label(format!("{}，{}", self.b.rows[i][0], self.b.rows[i][1])).role(Role::Image)
            .on_hover(cx.listener(move |c, h: &bool, _, cx| if *h && c.at != i + 1 { c.at = i + 1; cx.notify() })).on_click(cx.listener(move |c, _, _, cx| { c.at = i + 1; cx.notify() }))
            .child(div().w(relative(0.68)).max_w(px(26.)).h(relative(v / top)).rounded_t(px(4.)).bg(if i == at { t.ink(0) } else { soft })));
        let names = (0..n).map(|i| div().flex_1().min_w_0().flex().justify_center().when(i % every == 0, |d| d.child(div().flex_none().whitespace_nowrap().text_size(px(12.5)).text_color(if i == at { t.text } else { t.soft }).when(i == at, |d| d.font_weight(FontWeight::SEMIBOLD)).child(self.b.rows[i][0].clone()))));
        d.child(div().flex().items_baseline().gap(px(8.)).child(div().text_size(px(26.)).line_height(px(34.)).font_weight(FontWeight::SEMIBOLD).child(r[1].clone())).child(div().text_color(t.soft).child(r[0].clone())))
            .child(div().h(px(if self.big { 300. } else { 132. })).w_full().flex().children(bars)).child(div().w_full().h(px(1.)).mt(px(-6.)).bg(t.edge)).child(div().w_full().flex().children(names)).into_any_element()
    }

    fn deck(&mut self, cx: &mut C) -> AnyElement {
        let t = theme(cx);
        let one = self.b.rows.len() == 1 || ui::inner(self.big) < 461.; // 一行只放得下一张
        let mut d = div().w_full().flex().flex_wrap().gap(px(11.));
        for (i, x) in self.b.rows.clone().into_iter().enumerate() {
            let mut body = div().flex_1().flex().flex_col().gap(px(5.)).pt(px(8.));
            for p in x[2..].chunks(2) {
                let v = self.text(&p[1], 14.5, "v", |r| r, cx);
                body = body.child(if p[0].is_empty() { div().child(v) } else { div().flex().child(div().flex_none().w(px(70.)).pr(px(6.)).pt(px(2.)).text_size(px(14.)).text_color(t.soft).child(p[0].clone())).child(div().flex_1().min_w_0().child(v)) });
            }
            let title = self.text(&x[0], 16., "b", |r| r.bold(), cx);
            let say = format!("{}：{}", x[1], x[0]);
            let on = self.r.said(self.r.owner.store(cx).read(cx), &say);
            d = d.child(div().map(|d| if one { d.w_full().max_w(px(560.)) } else { d.flex_grow(1.).flex_basis(px(225.)).max_w(px(364.)) }).px(px(17.)).py(px(14.)).rounded(px(18.)).bg(t.card).border_1().border_color(t.line).flex().flex_col()
                .child(title).child(body).when(!x[1].is_empty(), |d| d.child(div().pt(px(12.)).child(ui::button(i, if on { "已经告诉她".into() } else { x[1].clone() }, false, !on, cx).when(!on, |b| b.on_click(cx.listener(move |c, _, _, cx| { let s = c.r.owner.store(cx); if !c.r.said(s.read(cx), &say) { s.update(cx, |s, cx| s.send(&say, cx)) } })))))));
        }
        d.into_any_element()
    }

    fn node(&mut self, id: usize, s: &str, on: bool, cx: &mut C) -> Stateful<Div> {
        let t = theme(cx);
        let r = self.text(s, 15., if on { "nb" } else { "n" }, |r| if on { r.bold().mid().still() } else { r.mid().still() }, cx);
        div().id(id).role(Role::Button).aria_label(s.to_string()).aria_selected(on).flex_1().min_w_0().min_h(px(42.)).px(px(9.)).py(px(7.)).rounded(px(12.)).border_1().border_color(if on { t.accent } else { t.edge }).bg(if on { t.tint() } else { t.back }).flex().items_center().cursor_pointer().hover(move |s| s.border_color(t.accent)).child(r)
    }
    fn say_more(&self, s: String, cx: &mut C) { self.r.owner.store(cx).update(cx, |_, cx| cx.emit(Did::Type(s))) }

    fn flow(&mut self, cx: &mut C) -> AnyElement {
        let t = theme(cx);
        let rows = md::layers(&self.b.rows);
        let i = self.at.min(self.b.rows.len() - 1);
        let last = i + 1 == self.b.rows.len();
        let mut d = self.sheet(cx).px(px(16.)).pt(px(14.)).pb(px(8.)).flex().flex_col();
        if !self.b.text.is_empty() { let h = self.text(&self.b.text.clone(), 14., "h", |r| r.tone(Tone::Soft), cx); d = d.child(div().pb(px(10.)).child(h)) }
        for (k, l) in rows.iter().enumerate() {
            if k > 0 { d = d.child(links(rows[k - 1].len(), l.len(), t.soft)) }
            let mut row = div().w_full().flex().items_stretch().gap(px(8.));
            for &n in l { let s = self.b.rows[n][0].clone(); row = row.child(self.node(n, &s, n == i, cx).on_click(cx.listener(move |c, _, _, cx| { c.at = n; cx.notify() }))) }
            d = d.child(row);
        }
        if self.b.rows.iter().any(|r| !r[1].is_empty()) {
            // 每一步的解释叠在一起量高度，换一步时卡片不会一高一矮地跳
            let mut box_ = div().grid().grid_cols(1).w_full().mt(px(13.)).px(px(13.)).py(px(9.)).rounded(px(12.)).bg(t.back);
            for (n, r) in self.b.rows.clone().iter().enumerate() {
                let on = n == i;
                let (a, b) = (self.text(&r[0], 13.5, "e", |r| r.tone(Tone::Accent).bold(), cx), self.text(if r[1].is_empty() { "这一步没有写解释，可以问问她。" } else { &r[1] }, 14.5, if r[1].is_empty() { "es" } else { "et" }, |x| if r[1].is_empty() { x.tone(Tone::Soft) } else { x }, cx));
                box_ = box_.child(div().col_start(1).row_start(1).min_w_0().flex().flex_col().when(!on, |d| d.invisible()).child(a).child(b));
            }
            d = d.child(box_);
        }
        d.child(div().pt(px(4.)).mx(px(-8.)).flex().justify_between()
            .child(ui::word("next", if last { "从头看" } else { "下一步" }, t.accent).on_click(cx.listener(move |c, _, _, cx| { c.at = if last { 0 } else { i + 1 }; cx.notify() })))
            .child(ui::word("ask", "问问她", t.accent).on_click(cx.listener(move |c, _, _, cx| c.say_more(format!("流程{}里的“{}”这一步：\n", if c.b.text.is_empty() { String::new() } else { format!("“{}”", c.b.text) }, c.b.rows[i][0]), cx))))).into_any_element()
    }

    fn branch(&mut self, cx: &mut C) -> AnyElement {
        let t = theme(cx);
        let k = self.key("b");
        let path: Vec<usize> = self.r.owner.store(cx).read(cx).kept(&k).unwrap_or("").bytes().map(|b| b.wrapping_sub(b'0') as usize).collect();
        let (steps, end) = md::walk(&self.b.rows, &path);
        let mut d = self.sheet(cx).px(px(16.)).pt(px(14.)).pb(px(if path.is_empty() { 16. } else { 8. })).flex().flex_col();
        if !self.b.text.is_empty() { let h = self.text(&self.b.text.clone(), 14., "h", |r| r.tone(Tone::Soft), cx); d = d.child(div().pb(px(8.)).child(h)) }
        for (n, s) in steps.iter().enumerate() {
            if n > 0 { d = d.child(div().py(px(7.)).child(links(1, 1, t.soft))) }
            let ask = self.text(&s.ask, 15.5, "a", |r| r.bold().mid(), cx);
            let across = s.to.len() as f32 * s.to.iter().map(|x| wide(&x.0)).fold(0., f32::max) <= 28.;
            let mut row = div().w_full().flex().gap(px(8.)).when(!across, |d| d.flex_col());
            for (i, (a, _)) in s.to.iter().enumerate() {
                let (k, mut p) = (k.clone(), path[..n.min(path.len())].to_vec()); p.push(i);
                row = row.child(self.node(n * 10 + i, a, s.pick == Some(i), cx).when(!across, |d| d.flex_none().w_full()).on_click(cx.listener(move |c, _, _, cx| { let v = p.iter().map(|x| x.to_string()).collect(); c.r.owner.store(cx).update(cx, |s, cx| s.keep(&k, Some(v), cx)); cx.notify() })));
            }
            d = d.child(div().w_full().pb(px(8.)).child(ask)).child(row);
        }
        if let Some(e) = &end { let r = self.text(e, 15.5, "end", |r| r, cx); d = d.child(div().py(px(7.)).child(links(1, 1, t.soft))).child(div().w_full().px(px(14.)).py(px(10.)).rounded(px(12.)).bg(t.tint()).child(r)) }
        d.when(!path.is_empty(), |d| d.child(div().pt(px(4.)).mx(px(-8.)).flex().justify_between()
            .child(ui::word("again", "重新来", t.soft).on_click(cx.listener(move |c, _, _, cx| { c.r.owner.store(cx).update(cx, |s, cx| s.keep(&k, None, cx)); cx.notify() })))
            .when(steps.iter().any(|s| s.pick.is_some()), |d| d.child(ui::word("ask", if end.is_none() { "问问她" } else { "让她接着帮" }, t.accent).on_click(cx.listener(move |c, _, _, cx| { let s = md::trail(&c.b.text, &steps, end.as_deref()); c.say_more(s, cx) })))))).into_any_element()
    }

    // ---------- 选时间：点上下两个，或者用滚轮拨 ----------
    fn time(&mut self, cx: &mut C) -> AnyElement {
        let t = theme(cx);
        let s = self.r.owner.store(cx); let s = s.read(cx);
        let after = self.r.after(s);
        if let Some(a) = after.first() {
            let pick = flat(a).starts_with(&flat(SETTLED)) && self.r.owns(s, a);
            return self.sheet(cx).px(px(17.)).py(px(12.)).flex().items_center().gap(px(10.)).child(icon(if pick { Icon::Tick } else { Icon::Clock }, 18., if pick { t.accent } else { t.soft })).child(if pick { div().child(a.trim().to_string()) } else { div().text_color(t.soft).child("没有选时间") }).into_any_element();
        }
        let k = self.key("t");
        let own = &self.b.rows[0][0];
        let now = s.kept(&k).filter(|v| v.len() == own.len() && day::moment(v).as_deref() == Some(*v)).unwrap_or(own).to_string();
        let (d, c) = day::split(&now);
        let (today, minute) = day::local(day::now());
        let fine = self.b.rows.iter().any(|r| day::split(&r[0]).1.is_some_and(|m| m % 5 != 0)) || c.is_some_and(|m| m % 5 != 0);
        let every = if fine { 1 } else { 5 };
        let past = d.is_some_and(|d| d < today || d == today && c.is_some_and(|c| c <= minute));
        let show = |d: i64| { let n = day::near(d, today); format!("{}{}", if n.is_empty() { String::new() } else { format!("{n} ") }, day::day_text(d)) };
        // 每个拨轮：上一个、现在、下一个
        let mut wheels: Vec<(&'static str, f32, Vec<String>, Vec<String>)> = vec![];
        if let Some(d) = d { wheels.push(("日期", 2.4, [-1, 0, 1].map(|x| show(d + x)).into(), [-1, 0, 1].map(|x| day::join(Some(d + x), c)).into())) }
        if let Some(m) = c {
            let hour = |x: i64| (m + x * 60).rem_euclid(1440);
            let min = |x: i64| m / 60 * 60 + (m % 60 + x * every).rem_euclid(60);
            wheels.push(("小时", 1., [-1, 0, 1].map(|x| format!("{:02}", hour(x) / 60)).into(), [-1, 0, 1].map(|x| day::join(d, Some(hour(x)))).into()));
            wheels.push(("分钟", 1., [-1, 0, 1].map(|x| format!("{:02}", min(x) % 60)).into(), [-1, 0, 1].map(|x| day::join(d, Some(min(x)))).into()));
        }
        let put = |v: String, k: String| cx.listener(move |c, _: &ClickEvent, _, cx| { c.r.owner.store(cx).update(cx, |s, cx| s.keep(&k, Some(v.clone()), cx)); cx.notify() });
        let mut row = div().w_full().flex().items_center().gap(px(8.));
        for (n, (name, w, l, to)) in wheels.into_iter().enumerate() {
            if name == "分钟" { row = row.child(div().text_size(px(19.)).font_weight(FontWeight::SEMIBOLD).child(":")) }
            let (k2, to2) = (k.clone(), to.clone());
            row = row.child(div().id(name).role(Role::SpinButton).aria_label(name).aria_value(l[1].clone()).flex_grow(w).flex_basis(px(0.)).flex().flex_col().rounded(px(12.)).bg(t.back).overflow_hidden()
                .on_scroll(cx.listener(move |c, ev: &ScrollEvent, _, cx| {
                    c.turn[n] -= f32::from(ev.delta.pixel_delta(px(24.)).y);
                    cx.stop_propagation(); // 拨的时候不带着聊天一起滚
                    if c.turn[n].abs() < 24. { return; }
                    let v = to2[if c.turn[n] > 0. { 2 } else { 0 }].clone(); c.turn[n] = 0.;
                    c.r.owner.store(cx).update(cx, |s, cx| s.keep(&k2, Some(v), cx)); cx.notify()
                }))
                .children((0..3).map(|i| { let on = i == 1; div().id(i).role(Role::Button).aria_label(l[i].clone()).h(px(34.)).flex().items_center().justify_center().whitespace_nowrap().map(|d| if on { d.text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).bg(t.tint()) } else { d.text_size(px(14.)).text_color(t.soft).cursor_pointer().hover(move |s| s.text_color(t.text)).on_click(put(to[i].clone(), k.clone())) }).child(l[i].clone()) })));
        }
        let mut b = self.sheet(cx).p(px(16.)).flex().flex_col().gap(px(12.)).when(!self.b.text.is_empty(), |d| d.child(self.head().child(self.b.text.clone()))).child(row);
        if self.b.rows.len() > 1 { b = b.child(div().flex().flex_wrap().gap(px(8.)).children(self.b.rows.iter().enumerate().map(|(i, r)| { let on = r[0] == now; div().id(100 + i).role(Role::Button).aria_selected(on).px(px(12.)).py(px(7.)).rounded(px(12.)).border_1().border_color(if on { t.accent } else { t.edge }).when(on, |d| d.bg(t.tint())).cursor_pointer().text_size(px(14.)).on_click(put(r[0].clone(), k.clone())).child(format!("{}{}", if r[1].is_empty() { String::new() } else { format!("{} ", r[1]) }, day::say(&r[0]))) }))) }
        let say = day::say(&now);
        let short = match say.split_once('（') { Some((a, b)) => format!("{a} {}", b.split_once('）').map_or("", |x| x.1)).trim().to_string(), None => say.clone() };
        b.child(ui::button("go", if past { "这个时间已经过了".into() } else { format!("就定 {short}") }, true, !past, cx).when(!past, |b| b.on_click(cx.listener(move |c, _, _, cx| if c.fresh(cx) { c.r.submit(&format!("{SETTLED}{say}"), cx) })))).into_any_element()
    }
}
impl Render for Card {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.b.kind { "学习" => crate::inline::render(self.r.owner, &self.b,self.progress.clone(),window,cx), "选项" => self.options(cx), "清单" | "多选" => self.ticks(cx), "图表" => self.chart(cx), "流程" => self.flow(cx), "分支" => self.branch(cx), "时间" => self.time(cx), _ => self.deck(cx) }
    }
}
/// 上一排 a 个、下一排 b 个，中间的线：先并到一条横线，再分下去
fn links(a: usize, b: usize, ink: Hsla) -> impl IntoElement {
    canvas(|_, _, _| (), move |r, _, window, _| {
        let (w, h) = (f32::from(r.size.width), f32::from(r.size.height));
        let q = |x: f32, y: f32| r.origin + point(px(x), px(y));
        let mid = |n: usize| (0..n).map(|k| (w - 8. * (n as f32 - 1.)) / n as f32 * (k as f32 + 0.5) + 8. * k as f32).collect::<Vec<f32>>();
        let (up, down, y, low) = (mid(a), mid(b), h * 0.42, h - 2.);
        let mut p = PathBuilder::stroke(px(1.3));
        let mut go = |l: &[(f32, f32)]| for (i, (x, y)) in l.iter().enumerate() { if i == 0 { p.move_to(q(*x, *y)) } else { p.line_to(q(*x, *y)) } };
        if a == b { for x in &up { go(&[(*x, 1.), (*x, low)]) } } else {
            for x in &up { go(&[(*x, 1.), (*x, y)]) }
            let all = || up.iter().chain(&down).copied();
            go(&[(all().fold(w, f32::min), y), (all().fold(0., f32::max), y)]);
            for x in &down { go(&[(*x, y), (*x, low)]) }
        }
        for x in &down { go(&[(x - 3.6, low - 3.6), (*x, low), (x + 3.6, low - 3.6)]) }
        if let Ok(p) = p.build() { window.paint_path(p, ink) }
    }).w_full().h(px(if a == 1 && b == 1 { 18. } else { 24. }))
}
