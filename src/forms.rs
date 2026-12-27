//! 两张要动手的卡：函数（拖参数，图和结果马上变）和草稿（点文字就能改）。
use crate::{input::{Changed, Enter, Input}, md::{Block, SEND, draft_text, wide}, plot::{self, Plot, Vals, neat, still}, rich::Rich, store::{Did, Reply}, theme::theme, ui};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

type Track = Rc<Cell<Bounds<Pixels>>>;
pub struct Plotter { owner: crate::Agent, pub big: bool, p: Plot, title: String, now: Vec<f64>, drag: Option<usize>, hover: Option<Point<Pixels>>, span: (f64, f64), ys: Rc<Vec<Vec<f64>>>, words: Vec<String>, dots: Rc<Vec<(f64, f64)>>, eqs: Vec<Entity<Rich>>, tracks: Vec<Track> }
impl Plotter {
    pub fn new(owner: crate::Agent, p: Plot, title: String, cx: &mut Context<Self>) -> Self {
        let size = if p.lines.len() > 1 { 17. } else { 19. };
        let eqs = p.lines.iter().map(|_| cx.new(|cx| Rich::new("", size, true, cx))).collect();
        let mut me = Plotter { owner, big: false, now: p.knobs.iter().map(|k| k.start).collect(), tracks: p.knobs.iter().map(|_| Rc::default()).collect(), p, title, drag: None, hover: None, span: (0., 1.), ys: Rc::default(), words: vec![], dots: Rc::default(), eqs };
        me.told(cx);
        me.span = me.home();
        me
    }
    fn home(&self) -> (f64, f64) { self.p.tall.filter(|t| !plot::lost(&self.ys, *t, true)).unwrap_or_else(|| plot::fit(&self.ys)) }
    fn vals(&self) -> Vals { self.p.knobs.iter().zip(&self.now).map(|(k, v)| (k.name.clone(), *v)).collect() }
    fn told(&mut self, cx: &mut Context<Self>) {
        let v = self.vals();
        self.ys = Rc::new(self.p.lines.iter().map(|l| plot::curve(&l.e, &self.p.x, &v)).collect());
        let (w, d) = plot::tell(&self.p, &v);
        self.words = w; self.dots = Rc::new(d);
        for (l, r) in self.p.lines.iter().zip(&self.eqs) { let (m, s) = (plot::typeset(l, &v), format!("{} = {}", l.name, plot::show(&l.e, &v))); r.update(cx, |r, cx| { r.set_tree(&m, s, false); cx.notify() }) }
        cx.notify()
    }
    fn put(&mut self, k: usize, v: f64, cx: &mut Context<Self>) { let v = self.p.knobs[k].snap(v); if v != self.now[k] { if v.floor()!=self.now[k].floor() {crate::sound::play("tick");} self.now[k] = v; self.told(cx) } }
    fn pull(&mut self, k: usize, x: Pixels, cx: &mut Context<Self>) { let b = self.tracks[k].get(); let t = f64::from(f32::from(x - b.origin.x) / f32::from(b.size.width).max(1.)).clamp(0., 1.); let n = &self.p.knobs[k]; self.put(k, n.lo + (n.hi - n.lo) * t, cx) }
    fn rest(&mut self, cx: &mut Context<Self>) { self.drag = None; if plot::lost(&self.ys, self.span, self.p.tall.is_some()) { self.span = plot::fit(&self.ys) } cx.notify() }
    fn graph(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (ys, span, dots, hover, me, t) = (self.ys.clone(), self.span, self.dots.clone(), self.hover, cx.entity(), theme(cx));
        let (x, v, lines) = (self.p.x.clone(), self.vals(), self.p.lines.clone());
        canvas(|b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal), move |b, hit, window, cx| {
            let text = |s: String, color: Hsla, size: f32, window: &Window| { let run = TextRun { len: s.len(), font: window.text_style().font(), color, background_color: None, underline: None, strikethrough: None }; window.text_system().shape_line(s.into(), px(size), &[run], None) };
            let names: Vec<_> = plot::ticks(span.0, span.1, 6.).into_iter().map(|y| (y, text(neat(y, 2), t.soft, 11.5, window))).collect();
            let foot = plot::ticks(x.lo, x.hi, 9.); let foot = if foot.iter().map(|y| wide(&neat(*y, 2))).sum::<f32>() < 26. { foot } else { plot::ticks(x.lo, x.hi, 4.) };
            let left = names.iter().fold(0., |a, n| f32::max(a, n.1.width().into())) + 8.;
            let (l, w) = (f32::from(b.left()) + left, f32::from(b.size.width) - left - 6.);
            let (top, h) = (f32::from(b.top()) + 7., f32::from(b.size.height) - 7. - 22.);
            if w <= 0. { return; }
            let half = { let h = span.1 * 0.5 - span.0 * 0.5; if h == 0. { 1. } else { h } };
            let at_x = |v: f64| l + ((v - x.lo) / (x.hi - x.lo)) as f32 * w;
            let at_y = |v: f64| ((top + h) as f64 - (v * 0.5 - span.0 * 0.5) / half * h as f64).clamp(-9e4, 9e4) as f32;
            let bar = |x: f32, y: f32, w: f32, h: f32, c: Hsla, window: &mut Window| window.paint_quad(fill(Bounds::new(point(px(x), px(y)), size(px(w), px(h))), c));
            for (y, s) in &names { let q = at_y(*y); if q < top - 1. || q > top + h + 1. { continue; } bar(l, q, w, 1., if *y == 0. { t.soft } else { t.line }, window); s.paint(point(px(l - 8.) - s.width(), px(q - 8.)), px(16.), TextAlign::Left, None, window, cx).ok(); }
            for n in foot { let q = at_x(n); bar(q, top, 1., h, if n == 0. { t.soft } else { t.line }, window); let s = text(neat(n, 2), t.soft, 11.5, window); let sw = f32::from(s.width()); s.paint(point(px((q - sw / 2.).min(l + w + 6. - sw)), px(top + h + 5.)), px(16.), TextAlign::Left, None, window, cx).ok(); }
            let area = Bounds::new(point(px(l), px(top - 2.)), size(px(w), px(h + 4.)));
            window.with_content_mask(Some(ContentMask { bounds: area }), |window| for (k, c) in ys.iter().enumerate() {
                let mut p = PathBuilder::stroke(px(2.5));
                if k == 1 { p = p.dash_array(&[px(7.), px(6.)]) }
                let (mut pen, mut was, mut any) = (false, 0., false);
                for (i, v) in c.iter().enumerate() {
                    if !v.is_finite() { pen = false; continue; }
                    if pen && (v * 0.5 - was * 0.5f64).abs() > half * 3. && v * was < 0. { pen = false } // 跳到另一头的不连线
                    let q = point(px(l + w * i as f32 / plot::DOTS as f32), px(at_y(*v).clamp(top - 3. * h, top + 4. * h)));
                    if pen { p.line_to(q); any = true } else { p.move_to(q) }
                    pen = true; was = *v;
                }
                if any && let Ok(p) = p.build() { window.paint_path(p, t.ink(k)) }
            });
            let dot = |x: f64, y: f64, c: Hsla, window: &mut Window| { let q = at_y(y); if y.is_finite() && (top - 2.0..=top + h + 2.).contains(&q) { for (r, c) in [(6.5, t.card), (4.5, c)] { window.paint_quad(fill(Bounds::new(point(px(at_x(x) - r), px(q - r)), size(px(2. * r), px(2. * r))), c).corner_radii(px(r))) } } };
            for (a, y) in dots.iter() { dot(*a, *y, if ys.len() > 1 { t.text } else { t.ink(0) }, window) }
            if let Some(m) = hover.filter(|m| area.contains(m)) {
                let a = x.lo + (x.hi - x.lo) * ((f32::from(m.x) - l) / w) as f64;
                let mut all = v.clone(); all.insert(x.name.clone(), a);
                let big = plot::peak(&ys);
                let read: Vec<f64> = lines.iter().map(|n| n.e.at(&all)).collect();
                bar(at_x(a), top, 1., h, t.text.opacity(0.5), window);
                for (i, y) in read.iter().enumerate() { dot(a, *y, t.ink(i), window) }
                let say: Vec<_> = std::iter::once(format!("{} = {}", x.name, x.say(a))).chain(lines.iter().zip(&read).map(|(n, y)| format!("{} = {}", n.name, neat(still(*y, big), 2)))).map(|s| text(s, t.text, 12.5, window)).collect();
                let s = size(say.iter().fold(px(0.), |a, l| a.max(l.width())) + px(20.), px(18. * say.len() as f32 + 12.));
                let o = point(if m.x + s.width + px(14.) < area.right() { m.x + px(12.) } else { m.x - s.width - px(12.) }, (m.y - s.height - px(8.)).max(area.top() + px(4.)));
                window.paint_quad(fill(Bounds::new(o, s), t.sheet).corner_radii(px(9.)).border_widths(px(1.)).border_color(t.edge));
                for (i, l) in say.iter().enumerate() { l.paint(o + point(px(10.), px(6. + 18. * i as f32)), px(18.), TextAlign::Left, None, window, cx).ok(); }
            }
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble { return; }
                let h = (hit.is_hovered(window) && me.read(cx).drag.is_none()).then_some(ev.position);
                if h != me.read(cx).hover { me.update(cx, |q, cx| { q.hover = h; cx.notify() }) }
            });
        }).w_full().h(px(if self.big { 440. } else { 260. }))
    }
    fn slider(&self, k: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let n = &self.p.knobs[k];
        let (v, held, track, me) = (self.now[k], self.drag == Some(k), self.tracks[k].clone(), cx.entity());
        let part = ((v - n.lo) / (n.hi - n.lo)) as f32;
        let bar = canvas(move |b, _, _| track.set(b), move |b, _, window, _| {
            let (mid, x) = (b.center().y, b.left() + b.size.width * part);
            for (z, c) in [(b.right(), t.line), (x, t.accent)] { window.paint_quad(fill(Bounds::from_corners(point(b.left(), mid - px(2.5)), point(z, mid + px(2.5))), c).corner_radii(px(2.5))) }
            let r = px(if held { 11. } else { 9. });
            window.paint_quad(fill(Bounds::new(point(x - r, mid - r), size(r * 2., r * 2.)), t.accent).corner_radii(r).border_widths(px(2.)).border_color(t.card));
            if held {
                let m = me.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| if phase == DispatchPhase::Bubble { m.update(cx, |q, cx| if q.drag == Some(k) { q.pull(k, ev.position.x, cx) }) });
                let m = me.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| if phase == DispatchPhase::Bubble { m.update(cx, |q, cx| q.rest(cx)) });
            }
        }).size_full();
        let name = if n.label.is_empty() { n.name.clone() } else { format!("{}（{}）", n.label, n.name) };
        let long = !n.label.is_empty();
        div().flex().items_center().gap(px(14.)).text_size(px(14.5))
            .child(div().flex_none().min_w(px(if long { 108. } else { 14. })).text_color(t.soft).child(name.clone()))
            .child(div().id(k).role(Role::Slider).aria_label(name).aria_numeric_value(v).aria_min_numeric_value(n.lo).aria_max_numeric_value(n.hi).flex_1().h(px(34.)).px(px(9.)).cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |q, ev: &MouseDownEvent, _, cx| { q.drag = Some(k); q.hover = None; q.pull(k, ev.position.x, cx); cx.stop_propagation(); cx.notify() })).child(bar))
            .child(div().flex_none().min_w(px(62.)).text_right().font_weight(FontWeight::SEMIBOLD).child(n.say(v)))
    }
}
impl Render for Plotter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let two = self.eqs.len() > 1;
        let same = self.now.iter().zip(&self.p.knobs).all(|(v, k)| *v == k.start);
        let rows: Vec<_> = (0..self.now.len()).map(|k| self.slider(k, cx).into_any_element()).collect();
        let x = &self.p.x;
        ui::sheet(cx).max_w(px(if self.big { 860. } else { 640. })).px(px(16.)).pt(px(14.)).pb(px(8.)).flex().flex_col().gap(px(6.))
            .when(!self.title.is_empty(), |d| d.child(div().text_size(px(13.5)).text_color(t.soft).child(self.title.clone())))
            .children(self.eqs.iter().enumerate().map(|(i, e)| div().flex().items_center().gap(px(9.)).when(two, |d| d.child(div().flex_none().w(px(22.)).flex().gap(px(4.)).children((0..if i == 0 { 1 } else { 2 }).map(|_| div().flex_1().h(px(2.5)).rounded_full().bg(t.ink(i)))))).child(div().flex_1().min_w_0().child(e.clone()))))
            .child(self.graph(cx))
            .when(!x.label.is_empty(), |d| d.child(div().text_right().text_size(px(12.5)).text_color(t.soft).child(format!("横轴：{}{}", x.label, if x.unit.is_empty() { String::new() } else { format!("（{}）", x.unit) }))))
            .child(div().min_h(px(44.)).text_size(px(14.)).line_height(px(22.)).text_color(t.soft).children(self.words.iter().map(|w| div().child(w.clone()))))
            .children(rows)
            .child(div().mx(px(-8.)).flex().justify_between()
                .child(ui::word("back", "恢复原来的", t.soft).when(same, |d| d.opacity(0.4)).on_click(cx.listener(move |q, _, _, cx| { if !same {crate::sound::play("undo");} q.now = q.p.knobs.iter().map(|k| k.start).collect(); q.told(cx); q.span = q.home() })))
                .child(ui::word("ask", "问问她", t.accent).on_click(cx.listener(|q, _, _, cx| {
                    let v = q.vals();
                    let eq = q.p.lines.iter().map(|l| format!("{} = {}", l.name, plot::show(&l.e, &v))).collect::<Vec<_>>().join("，");
                    let ks = q.p.knobs.iter().zip(&q.now).map(|(k, v)| format!("{} = {}", k.name, k.say(*v))).collect::<Vec<_>>().join("，");
                    let s = format!("函数卡{}现在是 {eq}{}。\n", if q.title.is_empty() { String::new() } else { format!("“{}”", q.title) }, if ks.is_empty() { ks } else { format!("（{ks}）") });
                    q.owner.store(cx).update(cx, |_, cx| cx.emit(Did::Type(s)))
                }))))
    }
}

pub struct Draft { pub big: bool, b: Block, r: Reply, boxes: Vec<Entity<Input>>, _subs: Vec<Subscription> }
impl Draft {
    pub fn new(b: Block, r: Reply, cx: &mut Context<Self>) -> Self {
        let mut subs = vec![];
        let boxes = b.rows.iter().enumerate().map(|(i, x)| {
            let body = x[0].is_empty();
            let text = r.owner.store(cx).read(cx).kept(&format!("{}:d:{}", r.id, x[0])).unwrap_or(&x[1]).to_string();
            let e = cx.new(|cx| { let mut e = Input::new("点这里填", if body { "正文".to_string() } else { x[0].clone() }, if body { Enter::Line } else { Enter::Next }, cx); e.set(&text, cx); e });
            subs.push(cx.subscribe(&e, move |d: &mut Self, e, _: &Changed, cx| {
                let (k, t) = (format!("{}:d:{}", d.r.id, d.b.rows[i][0]), e.read(cx).e.text.clone());
                let v = (t != d.b.rows[i][1]).then_some(t);
                d.r.owner.store(cx).update(cx, |s, cx| s.keep(&k, v, cx)); cx.notify()
            }));
            e
        }).collect();
        Draft { big: false, b, r, boxes, _subs: subs }
    }
    fn rows(&self, cx: &App) -> Vec<(String, String)> { self.b.rows.iter().zip(&self.boxes).map(|(r, e)| (r[0].clone(), e.read(cx).e.text.clone())).collect() }
}
impl Render for Draft {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let rows = self.rows(cx);
        let text = format!("{SEND}\n{}", draft_text(&rows));
        let s = self.r.owner.store(cx);
        let (sent, busy) = { let s = s.read(cx); (self.r.said(s, &text) && self.r.owns(s, &text), s.busy()) };
        for e in &self.boxes { if e.read(cx).locked != sent { e.update(cx, |e, _| e.locked = sent) } }
        let changed = rows.iter().zip(&self.b.rows).any(|(a, b)| a.1 != b[1]);
        let to = rows.iter().find(|r| r.0 == "收件人").map(|r| !r.1.trim().is_empty());
        let body = rows.last().map(|r| r.1.trim().to_string()).unwrap_or_default();
        let ready = to == Some(true) && !body.is_empty() && !busy;
        let mut d = ui::sheet(cx).max_w(px(if self.big { 860. } else { 640. })).px(px(17.)).py(px(12.)).flex().flex_col()
            .child(div().min_h(px(30.)).pb(px(6.)).flex().items_center().gap(px(10.)).child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(if self.b.text.is_empty() { "草稿".to_string() } else { self.b.text.clone() })).child(div().text_size(px(13.)).text_color(t.soft).child(if sent { "已经交给她" } else if changed { "改过了" } else { "点文字就能改" })));
        for (r, e) in self.b.rows.iter().zip(&self.boxes) {
            let long = r[0].is_empty();
            d = d.child(ui::rule(cx)).child(div().py(px(10.)).flex().line_height(px(24.)).text_size(px(15.)).when(!long, |d| d.child(div().flex_none().w(px(60.)).text_color(t.soft).child(r[0].clone()))).child(div().flex_1().min_w_0().when(long, |d| d.min_h(px(if self.big { 260. } else { 72. }))).child(e.clone())));
        }
        if sent { return d; }
        d.child(div().pt(px(2.)).flex().gap(px(10.))
                .child(ui::button("copy", "复制", false, true, cx).on_click(cx.listener(move |d, _, _, cx| { cx.write_to_clipboard(ClipboardItem::new_string(body.clone())); d.r.owner.store(cx).update(cx, |s, cx| s.tell("正文复制好了", cx)) })))
                .when(to.is_some(), |d| d.child(ui::button("go", "让她发送", true, ready, cx).when(ready, |b| b.on_click(cx.listener(|d, _, _, cx| {
                    let text = format!("{SEND}\n{}", draft_text(&d.rows(cx)));
                    let s = d.r.owner.store(cx); let s = s.read(cx);
                    if !s.busy() && !(d.r.said(s, &text) && d.r.owns(s, &text)) { d.r.submit(&text, cx) }
                }))))))
            .when(to.is_some() || changed, |d| d.child(div().pt(px(8.)).flex().items_center().min_h(px(36.)).child(div().flex_1().text_size(px(13.)).text_color(t.soft).child(if to.is_some() { "发出去之前还会让你确认" } else { "" }))
                .when(changed, |d| d.child(ui::word("undo", "还原", t.soft).on_click(cx.listener(|d, _, _, cx| { crate::sound::play("undo"); for (r, e) in d.b.rows.iter().zip(&d.boxes) { e.update(cx, |e, cx| e.set(&r[1], cx)) } })))
                    .child(ui::word("more", "让她接着改", t.accent).on_click(cx.listener(|d, _, _, cx| { let s = format!("在我改过的这一版上接着改：\n{}\n\n要改的地方：", draft_text(&d.rows(cx))); d.r.owner.store(cx).update(cx, |_, cx| cx.emit(Did::Type(s))) }))))))
    }
}
