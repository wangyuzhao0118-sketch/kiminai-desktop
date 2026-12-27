//! 到处都用的小零件：图标、按钮、卡片底板。
use crate::theme::{Theme, theme};
use gpui::{prelude::*, *};

#[derive(Clone, Copy)]
pub enum Icon { Up, Down, Stop, Tick, Clock, Page, Plus, List, Close, Side, Pic, Less, Quote, Star, Starred, Cal, Left, Right, Fold, Find, Pen, Pin, Book, Box, Bell, Sun, Learn, Tune, Above }
pub fn icon(k: Icon, s: f32, c: Hsla) -> impl IntoElement {
    canvas(|_, _, _| (), move |b, _, window, _| {
        let u = s / 24.;
        let q = |x: f32, y: f32| b.center() + point(px((x - 12.) * u), px((y - 12.) * u));
        if let Icon::Stop = k { return window.paint_quad(fill(Bounds::from_corners(q(5., 5.), q(19., 19.)), c).corner_radii(px(3. * u))); }
        let star: Vec<(f32, f32)> = (0..=10).map(|i| { let (a, r) = (i as f32 / 5. * std::f32::consts::PI, if i % 2 == 0 { 9.6 } else { 4.2 }); (12. + r * a.sin(), 12.6 - r * a.cos()) }).collect();
        if let Icon::Starred = k { let mut p = PathBuilder::fill(); for (i, (x, y)) in star.iter().enumerate() { if i == 0 { p.move_to(q(*x, *y)) } else { p.line_to(q(*x, *y)) } } if let Ok(p) = p.build() { window.paint_path(p, c) } return; }
        let mut p = PathBuilder::stroke(px((2.2 * u).max(1.4)));
        let mut go = |l: &[(f32, f32)]| for (i, (x, y)) in l.iter().enumerate() { if i == 0 { p.move_to(q(*x, *y)) } else { p.line_to(q(*x, *y)) } };
        match k {
            Icon::Up => { go(&[(12., 20.), (12., 4.)]); go(&[(5.5, 10.5), (12., 4.), (18.5, 10.5)]) }
            Icon::Down => { go(&[(12., 4.), (12., 20.)]); go(&[(5.5, 13.5), (12., 20.), (18.5, 13.5)]) }
            Icon::Tick => go(&[(5., 12.5), (10., 17.5), (19., 7.)]),
            Icon::Clock => { let l: Vec<(f32, f32)> = (0..=40).map(|i| { let a = i as f32 / 40. * std::f32::consts::TAU; (12. + 9. * a.sin(), 12. - 9. * a.cos()) }).collect(); go(&l); go(&[(12., 7.), (12., 12.), (15.5, 14.)]) }
            Icon::Page => { go(&[(14., 3.), (6., 3.), (6., 21.), (18., 21.), (18., 7.), (14., 3.), (14., 7.), (18., 7.)]); go(&[(9., 12.), (15., 12.)]); go(&[(9., 16.), (15., 16.)]) }
            Icon::Plus => { go(&[(12., 5.), (12., 19.)]); go(&[(5., 12.), (19., 12.)]) }
            Icon::List => for y in [6., 12., 18.] { go(&[(4., y), (20., y)]) },
            Icon::Close => { go(&[(6., 6.), (18., 18.)]); go(&[(18., 6.), (6., 18.)]) }
            Icon::Side => { go(&[(3., 5.), (21., 5.), (21., 19.), (3., 19.), (3., 5.)]); go(&[(14., 5.), (14., 19.)]) }
            Icon::Pic => { go(&[(3., 5.), (21., 5.), (21., 19.), (3., 19.), (3., 5.)]); go(&[(3., 17.), (9., 11.), (13., 15.), (16., 12.), (21., 17.)]) }
            Icon::Quote => { go(&[(4., 6.), (4., 18.)]); go(&[(9., 7.), (20., 7.)]); go(&[(9., 12.), (20., 12.)]); go(&[(9., 17.), (16., 17.)]) }
            Icon::Less => go(&[(5., 12.), (19., 12.)]),
            Icon::Star => go(&star),
            Icon::Cal => { go(&[(4., 6.), (20., 6.), (20., 20.), (4., 20.), (4., 6.)]); go(&[(4., 11.), (20., 11.)]); go(&[(8.5, 3.), (8.5, 7.)]); go(&[(15.5, 3.), (15.5, 7.)]) }
            Icon::Left => go(&[(15., 4.), (7., 12.), (15., 20.)]), Icon::Right => go(&[(9., 4.), (17., 12.), (9., 20.)]), Icon::Fold => go(&[(4., 9.), (12., 17.), (20., 9.)]),
            Icon::Find => { let l: Vec<(f32, f32)> = (0..=32).map(|i| { let a = i as f32 / 32. * std::f32::consts::TAU; (10.5 + 6.5 * a.sin(), 10.5 - 6.5 * a.cos()) }).collect(); go(&l); go(&[(15.3, 15.3), (20.5, 20.5)]) }
            Icon::Pen => { go(&[(4., 20.), (5., 15.5), (16.5, 4.), (20., 7.5), (8.5, 19.), (4., 20.)]); go(&[(13.5, 7.), (17., 10.5)]) }
            Icon::Pin => { go(&[(8., 3.), (16., 3.)]); go(&[(9.5, 3.), (9.5, 10.), (6., 14.), (18., 14.), (14.5, 10.), (14.5, 3.)]); go(&[(12., 14.), (12., 21.)]) }
            Icon::Book => { go(&[(6., 3.), (19., 3.), (19., 21.), (6., 21.), (6., 3.)]); go(&[(3.5, 8.), (8., 8.)]); go(&[(3.5, 16.), (8., 16.)]); go(&[(11., 8.), (15.5, 8.)]) }
            Icon::Box => go(&[(3., 6.), (9., 6.), (11., 8.5), (21., 8.5), (21., 19.), (3., 19.), (3., 6.)]),
            Icon::Bell => { go(&[(5., 17.), (7., 14.), (7., 10.), (8.5, 6.5), (12., 5.), (15.5, 6.5), (17., 10.), (17., 14.), (19., 17.), (5., 17.)]); go(&[(10., 20.), (14., 20.)]); go(&[(12., 3.), (12., 5.)]) }
            Icon::Sun => { let r = |i: f32, r: f32| { let a = i / 8. * std::f32::consts::TAU; (12. + r * a.sin(), 12. - r * a.cos()) };
                let l: Vec<(f32, f32)> = (0..=32).map(|i| r(i as f32 / 4., 4.)).collect(); go(&l); for i in 0..8 { go(&[r(i as f32, 7.3), r(i as f32, 9.6)]) } }
            Icon::Above => go(&[(4., 15.), (12., 7.), (20., 15.)]),
            Icon::Learn => { go(&[(12., 7.), (9., 5.), (3., 5.), (3., 18.), (9., 18.), (12., 20.), (15., 18.), (21., 18.), (21., 5.), (15., 5.), (12., 7.), (12., 20.)]) }
            Icon::Tune => { go(&[(3., 7.), (12., 7.)]); go(&[(18., 7.), (21., 7.)]); go(&[(15., 4.5), (15., 9.5)]); go(&[(3., 17.), (6., 17.)]); go(&[(12., 17.), (21., 17.)]); go(&[(9., 14.5), (9., 19.5)]) }
            Icon::Stop | Icon::Starred => {}
        }
        if let Ok(p) = p.build() { window.paint_path(p, c) }
    }).flex_none().size(px(s))
}
/// 大按钮；on 是 false 时变淡，点击由外面决定加不加
pub fn button(id: impl Into<ElementId>, t: impl Into<SharedString>, main: bool, on: bool, cx: &App) -> Stateful<Div> {
    let (c, t): (Theme, SharedString) = (theme(cx), t.into());
    div().id(id).role(Role::Button).aria_label(t.clone()).flex().items_center().justify_center().h(px(44.)).px(px(20.)).rounded(px(14.)).text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap()
        .map(|d| if main { d.bg(c.accent).text_color(c.on) } else { d.border_1().border_color(c.edge) })
        .map(|d| if on { d.cursor_pointer().hover(|s| s.opacity(0.88)).active(|s|s.opacity(0.68)) } else { d.opacity(0.45) }).child(t)
}
/// 只有字的按钮
pub fn word(id: impl Into<ElementId>, t: impl Into<SharedString>, c: Hsla) -> Stateful<Div> {
    let t: SharedString = t.into();
    div().id(id).role(Role::Button).aria_label(t.clone()).flex_none().px(px(8.)).py(px(6.)).rounded(px(8.)).cursor_pointer().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(c).hover(move |s| s.bg(c.opacity(0.1))).active(move|s|s.bg(c.opacity(0.17)).opacity(0.79)).child(t)
}
pub fn round(id: &'static str, name: &'static str, k: Icon, cx: &App) -> Stateful<Div> {
    let t = theme(cx);
    div().id(id).role(Role::Button).aria_label(name).flex_none().size(px(36.)).rounded_full().flex().items_center().justify_center().cursor_pointer().hover(move |s| s.bg(t.tint())).active(|s|s.opacity(0.64)).tooltip(tip(name)).child(icon(k, 18., t.soft))
}
/// 铺在一整块底下的按钮：上面的小按钮和它并排，不套在里面
pub fn under(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Stateful<Div> { div().id(id).role(Role::Button).aria_label(name).absolute().inset_0().cursor_pointer() }
/// 小选项，选中的变色
pub fn chip(id: impl Into<ElementId>, t: impl Into<SharedString>, on: bool, cx: &App) -> Stateful<Div> {
    let (c, t): (Theme, SharedString) = (theme(cx), t.into());
    div().id(id).role(Role::Button).aria_label(t.clone()).aria_selected(on).flex_none().h(px(32.)).px(px(13.)).rounded(px(10.)).border_1().flex().items_center().justify_center().text_size(px(13.5)).whitespace_nowrap().cursor_pointer()
        .map(|d| if on { d.bg(c.tint()).border_color(c.accent) } else { d.border_color(c.line).hover(move |s| s.border_color(c.edge)) }).child(t)
}
/// 只有图标的按钮，鼠标停一下说明是什么
struct Tip(SharedString);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        div().px(px(9.)).py(px(4.)).rounded(px(8.)).bg(t.sheet).border_1().border_color(t.line).shadow_md().font_family(".SystemUIFont").text_size(px(12.5)).text_color(t.text).child(self.0.clone())
    }
}
pub fn tip(name: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView { let s: SharedString = name.into(); move |_, cx| cx.new(|_| Tip(s.clone())).into() }
/// 弹出的小菜单；放在哪由外面定
pub fn menu(cx: &App) -> Div { let t = theme(cx); div().absolute().occlude().p(px(5.)).rounded(px(13.)).bg(t.sheet).border_1().border_color(t.line).shadow_lg().flex().flex_col().text_color(t.text) }
pub fn item(id: &'static str, name: &'static str, cx: &App) -> Stateful<Div> {
    let t = theme(cx);
    div().id(id).role(Role::Button).aria_label(name).w_full().min_h(px(34.)).px(px(10.)).py(px(6.)).rounded(px(9.)).flex().items_center().gap(px(8.)).cursor_pointer().text_size(px(13.5)).hover(move |s| s.bg(t.accent.opacity(0.08))).child(div().flex_1().min_w_0().child(name))
}
/// 能填字的框
pub fn field(i: &Entity<crate::input::Input>, window: &Window, cx: &App) -> Div {
    let t = theme(cx);
    div().w_full().min_w_0().px(px(12.)).py(px(7.)).rounded(px(11.)).bg(t.back).border_1().border_color(if i.focus_handle(cx).is_focused(window) { t.accent } else { t.line }).line_height(px(22.)).text_size(px(14.)).child(i.clone())
}
pub fn sheet(cx: &App) -> Div { let t = theme(cx); div().w_full().max_w(px(560.)).rounded(px(18.)).bg(t.card).border_1().border_color(t.line) }
pub fn rule(cx: &App) -> Div { div().w_full().flex_none().h(px(1.)).bg(theme(cx).line) }
pub fn dot(c: Hsla) -> Div { div().flex_none().size(px(8.)).rounded_full().bg(c) }

/// 聊天那一栏、右边工作区现在有多宽；卡片和表格按这个排
static ROOM: [std::sync::atomic::AtomicU32; 2] = [std::sync::atomic::AtomicU32::new(0), std::sync::atomic::AtomicU32::new(0)];
pub fn room(work: bool) -> f32 { f32::from_bits(ROOM[work as usize].load(std::sync::atomic::Ordering::Relaxed)) }
pub fn set_room(work: bool, w: f32) { ROOM[work as usize].store(w.to_bits(), std::sync::atomic::Ordering::Relaxed) }
/// 一栏里真正能放内容的宽度
pub fn inner(work: bool) -> f32 { (room(work) - 48.).clamp(120., if work { 860. } else { 740. }) }
