//! 多行输入框：拼音、语音输入、选字、复制粘贴、撤销。
use crate::{edit::Edit, theme::theme};
use gpui::{prelude::*, *};
use std::ops::Range;

actions!(input, [Backspace, Delete, WordBackspace, LineBackspace, Left, Right, Up, Down, WordLeft, WordRight, Home, End, Top, Bottom, SelectLeft, SelectRight, SelectUp, SelectDown, SelectWordLeft, SelectWordRight, SelectHome, SelectEnd, SelectAll, Paste, Cut, Copy, Undo, Redo, Send, Newline]);

pub fn bind_keys(cx: &mut App) {
    macro_rules! keys { ($($k:literal $a:ident),*) => { cx.bind_keys([$(KeyBinding::new($k, $a, Some("Input"))),*]) } }
    keys!("backspace" Backspace, "shift-backspace" Backspace, "delete" Delete, "alt-backspace" WordBackspace, "cmd-backspace" LineBackspace, "left" Left, "right" Right, "up" Up, "down" Down, "alt-left" WordLeft, "alt-right" WordRight, "cmd-left" Home, "cmd-right" End, "home" Home, "end" End, "ctrl-a" Home, "ctrl-e" End, "cmd-up" Top, "cmd-down" Bottom, "shift-left" SelectLeft, "shift-right" SelectRight, "shift-up" SelectUp, "shift-down" SelectDown, "alt-shift-left" SelectWordLeft, "alt-shift-right" SelectWordRight, "cmd-shift-left" SelectHome, "cmd-shift-right" SelectEnd, "cmd-a" SelectAll, "cmd-v" Paste, "cmd-x" Cut, "cmd-c" Copy, "cmd-z" Undo, "cmd-shift-z" Redo, "enter" Send, "shift-enter" Newline, "alt-enter" Newline);
    cx.bind_keys([KeyBinding::new("cmd-c", Copy, Some("Rich")), KeyBinding::new("cmd-a", SelectAll, Some("Rich"))]);
}

pub struct Sent(pub String);
pub struct Changed;
/// 按回车时：Send 发出去；Line 换行；Next 只有一行，交给外面处理
#[derive(Clone, Copy, PartialEq)]
pub enum Enter { Send, Line, Next }
/// 屏幕上的一行：start..end 是整段文字里的位置，x0 是它在没折行时的起点
struct Row { start: usize, end: usize, y: Pixels, x0: Pixels, line: usize, base: usize }
pub struct Input { pub smooth:bool, height:std::cell::Cell<f32>, focus: FocusHandle, pub e: Edit, hint: SharedString, label: SharedString, enter: Enter, most: usize, limit: usize, pub locked: bool, pub bare: bool, lines: Vec<WrappedLine>, rows: Vec<Row>, bounds: Bounds<Pixels>, lh: Pixels, scroll: Pixels, picking: bool, follow: bool }
impl EventEmitter<Sent> for Input {}
impl EventEmitter<Changed> for Input {}
impl Focusable for Input { fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() } }

impl Input {
    pub fn new(hint: &'static str, label: impl Into<SharedString>, enter: Enter, cx: &mut Context<Self>) -> Self {
        Input { smooth:false,height:std::cell::Cell::new(0.),focus: cx.focus_handle(), e: Edit::default(), hint: hint.into(), label: label.into(), enter, most: match enter { Enter::Send => 8, Enter::Line => 400, Enter::Next => 4 }, limit: if enter == Enter::Send { 8000 } else if enter == Enter::Line { 6000 } else { 500 }, locked: false, bare: false, lines: vec![], rows: vec![], bounds: Bounds::default(), lh: px(24.), scroll: px(0.), picking: false, follow: true }
    }
    pub fn hint(&mut self, h: &'static str) { self.hint = h.into() }
    pub fn set(&mut self, t: &str, cx: &mut Context<Self>) { self.e = Edit::default(); self.e.put(None, t); self.act(cx, |_| ()) }
    fn act(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self)) {
        let old = (self.e.text.clone(), self.e.sel.clone());
        f(self);
        if self.e.text != old.0 { if self.locked || self.e.text.chars().count() > self.limit.max(old.0.chars().count()) { (self.e.text, self.e.sel, self.e.marked) = (old.0, old.1, None) } else { cx.emit(Changed) } }
        self.follow = true; cx.notify()
    }
    fn row_of(&self, i: usize) -> Option<&Row> { self.rows.iter().find(|r| i >= r.start && i <= r.end).or(self.rows.last()) }
    fn x(&self, r: &Row, i: usize) -> Pixels { self.lines[r.line].unwrapped_layout.x_for_index(i.clamp(r.start, r.end) - r.base) - r.x0 }
    fn spot(&self, i: usize) -> Point<Pixels> { self.row_of(i).map_or(Point::default(), |r| point(self.x(r, i), r.y)) }
    /// p 从文字区的左上角算，已经加上滚动
    fn index(&self, p: Point<Pixels>) -> usize {
        let k = ((p.y / self.lh).floor().max(0.) as usize).min(self.rows.len().saturating_sub(1));
        let Some(r) = self.rows.get(k) else { return 0 };
        if self.e.text.is_empty() { return 0; }
        (r.base + self.lines[r.line].unwrapped_layout.closest_index_for_x(p.x + r.x0)).clamp(r.start, r.end)
    }
    fn at(&self, p: Point<Pixels>) -> usize { self.index(p - self.bounds.origin + point(px(0.), self.scroll)) }
    fn vertical(&self, down: bool) -> usize {
        let p = self.spot(self.e.head());
        if !down && p.y < self.lh { return 0; }
        if down && p.y + self.lh * 1.5 > self.lh * self.rows.len() as f32 { return self.e.text.len(); }
        self.index(p + point(px(0.), if down { self.lh * 1.5 } else { -self.lh * 0.5 }))
    }
    fn line_edge(&self, end: bool) -> usize { self.row_of(self.e.head()).map_or(0, |r| if end { r.end } else { r.start }) }
    fn copy(&mut self, cx: &mut Context<Self>) { if !self.e.sel.is_empty() { cx.write_to_clipboard(ClipboardItem::new_string(self.e.text[self.e.sel.clone()].into())) } }
    fn send(&mut self, cx: &mut Context<Self>) {
        if self.e.marked.is_some() || self.locked { return; } // 拼音还没选完时，回车不发送
        if self.enter == Enter::Line { return self.act(cx, |s| s.e.put(None, "\n")); }
        if self.enter == Enter::Next { cx.emit(Sent(self.e.text.clone())); return; }
        if self.e.text.trim().is_empty() && !self.bare { return; } // bare：带着引用或文件时，不写字也能发
        let t = self.e.take();
        cx.emit(Sent(t.trim().into()));
        self.act(cx, |_| ());
    }
    pub fn insert_tool(&mut self,text:&str,select:Range<usize>,cx:&mut Context<Self>)->bool {
        if self.locked || self.e.marked.is_some() || self.e.text.chars().count()-self.e.text[self.e.sel.clone()].chars().count()+text.chars().count()>self.limit {return false}
        self.act(cx,|s|{
            let start=s.e.sel.start;
            s.e.put(None,text);
            s.e.sel=start+select.start..start+select.end;
        });
        true
    }
    pub fn submit(&mut self, cx: &mut Context<Self>) { self.send(cx) }
    fn shape(text: &str, e: &Edit, hint: &SharedString, width: Pixels, window: &Window, cx: &App) -> Vec<WrappedLine> {
        let (style, t) = (window.text_style(), theme(cx));
        let (s, color) = if text.is_empty() { (hint.clone(), t.soft) } else { (text.to_string().into(), t.text) };
        let run = |len, under: bool| TextRun { len, font: style.font(), color, background_color: None, strikethrough: None, underline: under.then(|| UnderlineStyle { color: Some(t.accent), thickness: px(1.5), wavy: false }) };
        let runs: Vec<TextRun> = match &e.marked {
            Some(m) if !text.is_empty() => [run(m.start, false), run(m.len(), true), run(s.len() - m.end, false)].into_iter().filter(|r| r.len > 0).collect(),
            _ => vec![run(s.len(), false)],
        };
        window.text_system().shape_text(s, style.font_size.to_pixels(window.rem_size()), &runs, Some(width), None).map(|l| l.into_vec()).unwrap_or_default()
    }
}

impl EntityInputHandler for Input {
    fn text_for_range(&mut self, r: Range<usize>, real: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let r = self.e.range8(&r);
        real.replace(self.e.range16(&r));
        Some(self.e.text[r].into())
    }
    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> { Some(UTF16Selection { range: self.e.range16(&self.e.sel), reversed: self.e.back }) }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> { self.e.marked.as_ref().map(|r| self.e.range16(r)) }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) { self.act(cx, |s| s.e.marked = None) }
    fn replace_text_in_range(&mut self, r: Option<Range<usize>>, s: &str, _: &mut Window, cx: &mut Context<Self>) {
        let r = r.map(|r| self.e.range8(&r));
        self.act(cx, |i| i.e.put(r, &s.replace("\r\n", "\n").replace('\r', "\n")))
    }
    fn replace_and_mark_text_in_range(&mut self, r: Option<Range<usize>>, s: &str, pick: Option<Range<usize>>, _: &mut Window, cx: &mut Context<Self>) {
        let r = r.map(|r| self.e.range8(&r));
        self.act(cx, |i| i.e.mark(r, s, pick))
    }
    fn bounds_for_range(&mut self, r: Range<usize>, b: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let r = self.e.range8(&r);
        let (a, z) = (self.spot(r.start), self.spot(r.end));
        let w = if a.y == z.y { (z.x - a.x).max(px(1.)) } else { px(1.) };
        Some(Bounds::new(b.origin + a - point(px(0.), self.scroll), size(w, self.lh)))
    }
    fn character_index_for_point(&mut self, p: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> { Some(crate::edit::to16(&self.e.text, self.at(p))) }
    fn set_selected_text_range(&mut self, r: Range<usize>, _: &mut Window, cx: &mut Context<Self>) { let r = self.e.range8(&r); self.act(cx, |s| { s.e.sel = r; s.e.back = false }) }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> { Some(crate::edit::to16(&self.e.text, self.e.text.len())) }
}

struct Words(Entity<Input>);
impl Element for Words {
    type RequestLayoutState = ();
    type PrepaintState = Vec<PaintQuad>;
    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }
    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, _: &mut App) -> (LayoutId, ()) {
        let me = self.0.clone();
        let style = Style { size: Size { width: relative(1.).into(), height: Length::Auto }, ..Default::default() };
        (window.request_measured_layout(style, move |known, room, window, cx| {
            let w = known.width.unwrap_or(match room.width { AvailableSpace::Definite(w) => w, _ => px(600.) });
            let i = me.read(cx);
            let n: usize = Input::shape(&i.e.text, &i.e, &i.hint, w, window, cx).iter().map(|l| l.wrap_boundaries().len() + 1).sum();
            let target=f32::from(window.line_height())*n.clamp(1,i.most) as f32;
            let prev=i.height.get();
            let h=if i.smooth && prev>0. && (target-prev).abs()>0.7 {
                // Measured layout runs before GPUI has a current paint view.
                // Schedule against the window, never window.current_view().
                let editor=me.entity_id();
                window.on_next_frame(move|_,cx|cx.notify(editor));
                prev+(target-prev)*0.35
            } else {target};
            i.height.set(h);
            size(w,px(h))
        }), ())
    }
    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, b: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) -> Vec<PaintQuad> {
        let i = self.0.read(cx);
        let lines = Input::shape(&i.e.text, &i.e, &i.hint, b.size.width, window, cx);
        let (lh, t) = (window.line_height(), theme(cx));
        let focused = i.focus.is_focused(window);
        self.0.update(cx, |i, _| {
            let (mut rows, mut base, mut y) = (vec![], 0, px(0.));
            for (k, l) in lines.iter().enumerate() {
                let u = &l.unwrapped_layout;
                let cuts: Vec<usize> = l.wrap_boundaries().iter().map(|w| u.runs[w.run_ix].glyphs[w.glyph_ix].index).collect();
                let mut from = 0;
                for to in cuts.into_iter().chain([l.len()]) { rows.push(Row { start: base + from, end: base + to, y, x0: u.x_for_index(from), line: k, base }); y += lh; from = to }
                base += l.len() + 1;
            }
            if i.e.text.is_empty() { rows = vec![Row { start: 0, end: 0, y: px(0.), x0: px(0.), line: 0, base: 0 }] }
            i.lines = lines; i.rows = rows; i.bounds = b; i.lh = lh;
            let most = (y - b.size.height).max(px(0.));
            if i.follow { let c = i.spot(i.e.head()).y; i.scroll = i.scroll.min(c).max(c + lh - b.size.height); i.follow = false }
            i.scroll = i.scroll.clamp(px(0.), most);
            let top = b.origin - point(px(0.), i.scroll);
            if i.e.sel.is_empty() {
                let p = i.spot(i.e.head());
                return if focused { vec![fill(Bounds::new(top + p + point(px(0.), lh * 0.12), size(px(2.), lh * 0.76)), t.accent)] } else { vec![] };
            }
            let s = i.e.sel.clone();
            i.rows.iter().filter(|r| r.start <= s.end && r.end >= s.start).map(|r| {
                let (a, z) = (i.x(r, s.start), i.x(r, s.end));
                fill(Bounds::new(top + point(a, r.y), size((z - a).max(if s.end > r.end { px(5.) } else { px(0.) }), lh)), t.accent.opacity(if focused { 0.28 } else { 0.14 }))
            }).collect()
        })
    }
    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, b: Bounds<Pixels>, _: &mut (), quads: &mut Vec<PaintQuad>, window: &mut Window, cx: &mut App) {
        let focus = self.0.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(b, self.0.clone()), cx);
        window.with_content_mask(Some(ContentMask { bounds: b.dilate(px(2.)) }), |window| {
            for q in quads.drain(..) { window.paint_quad(q) }
            let (lh, mut y, lines) = self.0.update(cx, |i, _| (i.lh, b.origin.y - i.scroll, std::mem::take(&mut i.lines)));
            for l in &lines { l.paint(point(b.origin.x, y), lh, TextAlign::Left, None, window, cx).ok(); y += lh * (l.wrap_boundaries().len() + 1) as f32 }
            self.0.update(cx, |i, _| i.lines = lines);
        });
        let me = self.0.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| if phase == DispatchPhase::Bubble && me.read(cx).picking { me.update(cx, |i, cx| { let k = i.at(ev.position); i.act(cx, |i| i.e.pull(k)) }) });
        let me = self.0.clone();
        window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| if me.read(cx).picking { me.update(cx, |i, _| i.picking = false) });
    }
}

impl Render for Input {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        macro_rules! on { ($d:expr, $($a:ident => |$s:ident| $f:expr),* $(,)?) => { $d$(.on_action(cx.listener(|me: &mut Self, _: &$a, _, cx| me.act(cx, |$s| $f))))* } }
        let d = div().id(("e", cx.entity_id())).key_context("Input").track_focus(&self.focus).role(Role::MultilineTextInput).aria_label(self.label.clone()).aria_value(self.e.text.clone()).aria_placeholder(self.hint.clone()).cursor(CursorStyle::IBeam).w_full();
        let d = on!(d,
            Backspace => |s| { let i = s.e.head(); s.e.cut(s.e.prev(i)..i) }, Delete => |s| { let i = s.e.head(); s.e.cut(i..s.e.next(i)) },
            WordBackspace => |s| { let i = s.e.head(); s.e.cut(s.e.word_left(i)..i) }, LineBackspace => |s| { let i = s.e.head(); s.e.cut(s.line_edge(false)..i) },
            Left => |s| { let i = if s.e.sel.is_empty() { s.e.prev(s.e.head()) } else { s.e.sel.start }; s.e.go(i) }, Right => |s| { let i = if s.e.sel.is_empty() { s.e.next(s.e.head()) } else { s.e.sel.end }; s.e.go(i) },
            Up => |s| { let i = s.vertical(false); s.e.go(i) }, Down => |s| { let i = s.vertical(true); s.e.go(i) },
            WordLeft => |s| { let i = s.e.word_left(s.e.head()); s.e.go(i) }, WordRight => |s| { let i = s.e.word_right(s.e.head()); s.e.go(i) },
            Home => |s| { let i = s.line_edge(false); s.e.go(i) }, End => |s| { let i = s.line_edge(true); s.e.go(i) }, Top => |s| s.e.go(0), Bottom => |s| s.e.go(s.e.text.len()),
            SelectLeft => |s| { let i = s.e.prev(s.e.head()); s.e.pull(i) }, SelectRight => |s| { let i = s.e.next(s.e.head()); s.e.pull(i) },
            SelectUp => |s| { let i = s.vertical(false); s.e.pull(i) }, SelectDown => |s| { let i = s.vertical(true); s.e.pull(i) },
            SelectWordLeft => |s| { let i = s.e.word_left(s.e.head()); s.e.pull(i) }, SelectWordRight => |s| { let i = s.e.word_right(s.e.head()); s.e.pull(i) },
            SelectHome => |s| { let i = s.line_edge(false); s.e.pull(i) }, SelectEnd => |s| { let i = s.line_edge(true); s.e.pull(i) },
            SelectAll => |s| { s.e.go(0); s.e.pull(s.e.text.len()) }, Undo => |s| s.e.undo(), Redo => |s| s.e.redo(), Newline => |s| if s.enter != Enter::Next { s.e.put(None, "\n") },
        );
        d.on_action(cx.listener(|s, _: &Send, _, cx| s.send(cx)))
            .on_action(cx.listener(|s, _: &Copy, _, cx| s.copy(cx)))
            // 有些语音软件不走输入法，直接通过辅助功能写字
            .on_a11y_action(AccessibleAction::SetValue, { let me = cx.entity(); move |d, _, cx| if let Some(accesskit::ActionData::Value(v)) = d { me.update(cx, |s, cx| s.act(cx, |s| { let n = s.e.text.len(); s.e.put(Some(0..n), v) })) } })
            .on_a11y_action(AccessibleAction::ReplaceSelectedText, { let me = cx.entity(); move |d, _, cx| if let Some(accesskit::ActionData::Value(v)) = d { me.update(cx, |s, cx| s.act(cx, |s| s.e.put(None, v))) } })
            .on_action(cx.listener(|s, _: &Cut, _, cx| { s.copy(cx); s.act(cx, |s| s.e.cut(0..0)) }))
            .on_action(cx.listener(|s, _: &Paste, _, cx| if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) { s.act(cx, |s| { let t = t.replace("\r\n", "\n").replace('\r', "\n"); s.e.put(None, &if s.enter == Enter::Next { t.replace('\n', " ") } else { t }) }) }))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, ev: &MouseDownEvent, window, cx| {
                window.focus(&s.focus, cx);
                let k = s.at(ev.position);
                s.picking = ev.click_count == 1;
                s.act(cx, |s| match ev.click_count {
                    2 => { let w = s.e.word_at(k); s.e.go(w.start); s.e.pull(w.end) }
                    n if n > 2 => { s.e.go(0); s.e.pull(s.e.text.len()) }
                    _ if ev.modifiers.shift => s.e.pull(k),
                    _ => s.e.go(k),
                })
            }))
            .when(self.enter == Enter::Send, |d| d.on_scroll(cx.listener(|s, ev: &ScrollEvent, _, cx| { s.scroll -= ev.delta.pixel_delta(s.lh).y; cx.notify() })))
            .child(Words(cx.entity()))
    }
}
