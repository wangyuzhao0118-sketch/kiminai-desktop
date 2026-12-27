//! 能选字、能复制的一段文字，里面可以夹公式、粗体、代码、链接；单独一行的 $$公式$$ 居中放大。
//! 复制时公式变回 LaTeX 原文。
use crate::{edit::word_in, input::{Copy, SelectAll}, math::{Cell, Setter}, md::{self, Face, Piece}, tex, theme::theme};
use gpui::{prelude::*, *};
use std::{cell::RefCell, ops::Range, rc::Rc};

enum Kind { Text(Face), Math { parts: Vec<tex::Mx>, big: bool } }
struct Run { at: Range<usize>, kind: Kind }
struct Para { at: Range<usize>, runs: Vec<Run> }
enum Ink { Text(ShapedLine), Math(Cell) }
struct Frag { strip: Option<crate::strips::Strip>, x: f32, w: f32, at: Range<usize>, code: bool, ink: Ink }
struct Line { top: f32, h: f32, base: f32, w: f32, mid: bool, at: Range<usize>, frags: Vec<Frag> }
impl Line {
    fn prepare(&self, b: Bounds<Pixels>, window: &mut Window, cache: &crate::strips::Cache) {
        let left = b.left() + px(self.dx(b.size.width.into()));
        for f in &self.frags {
            if let (Ink::Text(s), Some(strip)) = (&f.ink, &f.strip) {
                strip.prepare(s, left + px(f.x), window, cache);
            }
        }
    }
}
impl Line { fn dx(&self, room: f32) -> f32 { if self.mid { ((room - self.w) / 2.).max(0.) } else { 0. } } }
#[derive(PartialEq)]
struct LayoutKey {
    room: f32, em: f32, spacing: f32, scale: f32, font: Font, color: Hsla, link: Hsla,
}
struct Laid { resume: Option<usize>, has_strips: bool, key: LayoutKey, lines: Vec<Line>, w: f32, h: f32 }

// Match LineLayout::x_for_index, including repeated and non-monotone source
// indices. Scanning the line for every possible CJK break was quadratic.
fn advances(len: usize, width: Pixels, glyphs: impl Iterator<Item=(usize,Pixels)>) -> Vec<Pixels> {
    let mut x = vec![width; len + 1];
    let mut next = 0;
    for (i,pos) in glyphs {
        if i < next { continue }
        let end = i.min(len) + 1;
        x[next..end].fill(pos);
        next = end;
        if next == x.len() { break }
    }
    x
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone { Text, Soft, Accent }
/// still：不能选字，点下去算点它外面的按钮
pub struct Rich { pub spacing:f32, pub zoom:f32, focus: FocusHandle, plain: String, paras: Vec<Para>, size: f32, tone: Tone, bold: bool, mid: bool, mono: bool, still: bool, pub sel: (usize, usize), pub picking: bool, hover: bool, laid: Rc<RefCell<Option<Laid>>>, pub bounds: Bounds<Pixels>, pub lit: bool, pub seen: u64 }
/// 正在哪一段文字上选；右边的文档靠它把选择接到别的段落
pub struct Grab(pub Option<(WindowId, WeakEntity<Rich>)>);
impl Global for Grab {}
/// 第几次画界面；没画到的段落，记着的位置就是旧的
pub static FRAME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn frame() -> u64 { FRAME.load(std::sync::atomic::Ordering::Relaxed) }

fn parse(src: &str, marks: bool) -> (String, Vec<Para>) {
    let (mut plain, mut paras) = (String::new(), vec![]);
    for (k, l) in src.lines().enumerate() {
        if k > 0 { plain.push('\n') }
        let start = plain.len();
        let mut runs = vec![];
        let t = l.trim();
        let whole = t.strip_prefix("$$").and_then(|x| x.strip_suffix("$$")).filter(|x| marks && t.len() > 4 && !x.contains("$$")).and_then(tex::tex);
        if let Some(m) = whole {
            plain.push_str(t);
            runs.push(Run { at: start..plain.len(), kind: Kind::Math { parts: tex::pieces(&m), big: true } });
        } else {
            for p in if marks { md::inline(l) } else if l.is_empty() { vec![] } else { vec![Piece::Text(l.into(), Face::default())] } {
                let a = plain.len();
                let kind = match p {
                    Piece::Text(t, f) => { plain.push_str(&t); Kind::Text(f) }
                    Piece::Math { raw, src } => { plain.push_str(&raw); tex::tex(&src).map_or(Kind::Text(Face::default()), |m| Kind::Math { parts: tex::pieces(&m), big: false }) }
                };
                runs.push(Run { at: a..plain.len(), kind });
            }
        }
        paras.push(Para { at: start..plain.len(), runs });
    }
    (plain, paras)
}
/// 能在这里折行吗：汉字之间可以，标点不放在行首
fn breaks(a: char, b: char) -> bool {
    let wide = |c: char| c as u32 >= 0x2E80;
    if "，。、；：？！）】》”’」』…·,.;:?!)]}%".contains(b) || "（【《“‘「『([{".contains(a) || b == ' ' { return false; }
    a == ' ' || a == '-' || wide(a) || wide(b) || "”’）】》，。、；：？！".contains(a)
}

impl Focusable for Rich { fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() } }
impl Rich {
    pub fn new(src: &str, size: f32, marks: bool, cx: &mut Context<Self>) -> Self {
        let (plain, paras) = parse(src, marks);
        Rich { spacing:1., zoom:1., focus: cx.focus_handle(), plain, paras, size, tone: Tone::Text, bold: false, mid: false, mono: false, still: false, sel: (0, 0), picking: false, hover: false, laid: Rc::default(), bounds: Bounds::default(), lit: false, seen: 0 }
    }
    // Append-only streaming. Everything before the last source line has
    // already been shaped with the same font, width and color.
    pub fn extend_text(&mut self,src:&str,marks:bool) {
        let (plain,paras)=parse(src,marks);
        let stable=self.paras.len().saturating_sub(1);
        if let Some(l)=self.laid.borrow_mut().as_mut() {
            l.resume=Some(l.resume.unwrap_or(stable).min(stable));
        }
        if !plain.starts_with(&self.plain) {self.sel=(0,0);self.picking=false}
        self.plain=plain;
        self.paras=paras;
    }
    pub fn tone(mut self, t: Tone) -> Self { self.tone = t; self }
    pub fn bold(mut self) -> Self { self.bold = true; self }
    pub fn mid(mut self) -> Self { self.mid = true; self }
    pub fn mono(mut self) -> Self { self.mono = true; self }
    pub fn still(mut self) -> Self { self.still = true; self }
    /// 直接给一棵排好的公式；source 是复制和朗读用的文字
    pub fn set_tree(&mut self, m: &tex::Mx, source: String, big: bool) { self.paras = vec![Para { at: 0..source.len(), runs: vec![Run { at: 0..source.len(), kind: Kind::Math { parts: tex::pieces(m), big } }] }]; self.plain = source; self.sel = (0, 0); self.laid.borrow_mut().take(); }
    fn color(&self, cx: &App) -> Hsla { let t = theme(cx); match self.tone { Tone::Text => t.text, Tone::Soft => t.soft, Tone::Accent => t.accent } }
    pub fn len(&self) -> usize { self.plain.len() }
    pub fn picked(&self) -> &str { &self.plain[self.chosen()] }
    fn chosen(&self) -> Range<usize> { self.sel.0.min(self.sel.1)..self.sel.0.max(self.sel.1) }
    // Selection, hover and scrolling only move or recolor decorations.
    // Keep the measured text and formula runs as long as their inputs match.
    fn measure(&self, room: f32, window: &Window, cx: &App) -> (f32,f32) {
        let key = LayoutKey {
            room, em: self.size * self.zoom, spacing: self.spacing, scale: window.scale_factor(),
            font: window.text_style().font(), color: self.color(cx), link: theme(cx).accent,
        };
        if let Some(l) = self.laid.borrow().as_ref().filter(|l| l.key == key && l.resume.is_none()) {
            return (l.w,l.h)
        }
        let layout = self.lay(key, window);
        let size = (layout.w,layout.h);
        *self.laid.borrow_mut() = Some(layout);
        size
    }
    fn lay(&self, key: LayoutKey, window: &Window) -> Laid {
        let (room, e, color, link) = (key.room, key.em, key.color, key.link);
        let set = Setter { window, color, least: e * 0.62 };
        let shape = |at: Range<usize>, face: &Face| {
            let mut f = key.font.clone();
            let mono = self.mono || face.code;
            if mono { f = font("Menlo") }
            if self.bold || face.bold { f.weight = FontWeight::SEMIBOLD }
            if face.italic { f.style = FontStyle::Italic }
            let c = if face.link.is_some() { link } else { color };
            window.text_system().shape_line(self.plain[at.clone()].to_string().into(), px(if mono && !self.mono { e * 0.9 } else { e }), &[TextRun { len: at.len(), font: f, color: c, background_color: None, underline: None, strikethrough: face.strike.then(|| StrikethroughStyle { thickness: px(1.), color: Some(c) }) }], None)
        };
        let (up0, down0) = (e * (1.2 + (self.spacing-1.)*0.86), e * (0.52 + (self.spacing-1.)*0.86));
        let (mut lines, mut y, mut most): (Vec<Line>, f32, f32) = (vec![], 0., 0.);
        let mut start=0;
        if let Some(mut partial)=self.laid.borrow_mut().take()
            && partial.key==key && let Some(i)=partial.resume && i>0 && i<self.paras.len() {
            let cut=self.paras[i].at.start;
            partial.lines.truncate(partial.lines.partition_point(|l|l.at.start<cut));
            lines=partial.lines;
            most=lines.iter().map(|l|l.w).fold(0.,f32::max);
            y=lines.last().map_or(0.,|l|l.top+l.h);
            start=i;
        }
        for (k, p) in self.paras.iter().enumerate().skip(start) {
            let big = matches!(p.runs.first(), Some(Run { kind: Kind::Math { big: true, .. }, .. }));
            if k > 0 { y += if big || p.at.is_empty() { e * 0.3 } else { e * 0.45 } }
            let mut row: Vec<Frag> = vec![];
            let mut x = 0.;
            let mut flush = |row: &mut Vec<Frag>, x: &mut f32, end: usize| {
                let (mut up, mut down) = (up0, down0);
                for f in row.iter() { if let Ink::Math(c) = &f.ink { up = up.max(c.up + 0.25 * e); down = down.max(c.down + 0.25 * e) } }
                let w = row.last().map_or(0., |f| f.x + f.w);
                most = most.max(w);
                let start = row.first().map_or(end, |f| f.at.start);
                lines.push(Line { top: y, h: up + down, base: y + up, w, mid: big || self.mid, at: start..end, frags: std::mem::take(row) });
                y += up + down;
                *x = 0.;
            };
            for r in &p.runs {
                match &r.kind {
                    Kind::Text(face) => {
                        let s = &self.plain[r.at.clone()];
                        let whole = shape(r.at.clone(), face);
                        let push = |row: &mut Vec<Frag>, x: &mut f32, a: usize, b: usize, l: ShapedLine| {
                            let mut w = f32::from(l.width());
                            if b == s.len() && s.ends_with(['，','。','、','；','：','！','？','）','】','》'])
                                && p.runs.iter().any(|n| n.at.start == r.at.end && !n.at.is_empty()) {
                                // Leave a full-width punctuation cell before a formula or font change.
                                let z = s.char_indices().last().map_or(0, |(i, _)| i);
                                w = w.max(f32::from(l.x_for_index(z.saturating_sub(a))) + e);
                            }
                            let strip = crate::strips::Strip::new(&l, if face.link.is_some() { link } else { color }, face.strike);
                            row.push(Frag { strip, x:*x, w, at:r.at.start+a..r.at.start+b, code:face.code, ink:Ink::Text(l) });
                            *x += w;
                        };
                        if s.is_empty() { continue }
                        if x + f32::from(whole.width()) <= room + 0.6 {
                            push(&mut row, &mut x, 0, s.len(), whole);
                            continue
                        }
                        let xs = advances(s.len(), whole.width(),
                            whole.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| (g.index,g.position.x))));
                        let wide = |a:usize,b:usize| f32::from(xs[a + s[a..b].trim_end().len()] - xs[a]);
                        let push = |row:&mut Vec<Frag>,x:&mut f32,a:usize,b:usize| {
                            if b > a { push(row,x,a,b,shape(r.at.start+a..r.at.start+b,face)); }
                        };
                        let cuts = s.char_indices().zip(s.char_indices().skip(1))
                            .filter(|((_,a),(_,b))| breaks(*a,*b))
                            .map(|(_, (i,_))| i).chain(std::iter::once(s.len()));
                        let (mut from, mut last) = (0, 0);
                        for c in cuts {
                            if x + wide(from, c) > room + 0.6 {
                                if last > from { push(&mut row, &mut x, from, last); from = last }
                                if !row.is_empty() { flush(&mut row, &mut x, r.at.start + from) }
                                // 一个词比一行还长（网址）：硬断
                                while wide(from, c) > room + 0.6 {
                                    let mut z = from;
                                    for (i, ch) in s[from..c].char_indices() { let n = from + i + ch.len_utf8(); if wide(from, n) > room + 0.6 && z > from { break } z = n }
                                    if z >= c { break }
                                    push(&mut row, &mut x, from, z);
                                    flush(&mut row, &mut x, r.at.start + z);
                                    from = z;
                                }
                            }
                            last = c;
                        }
                        push(&mut row, &mut x, from, s.len());
                    }
                    Kind::Math { parts, big } => for m in parts {
                        let mut c = set.cell(m, if *big { e * 1.12 } else { e }, *big, false);
                        if c.w > room { c = set.cell(m, (e * room / c.w * 0.98).max(e * 0.62), *big, false) }
                        if x + c.w > room + 0.6 && !row.is_empty() { flush(&mut row, &mut x, r.at.start) }
                        let w = c.w;
                        row.push(Frag { strip: None, x, w, at: r.at.clone(), code: false, ink: Ink::Math(c) });
                        x += w;
                    }
                }
            }
            flush(&mut row, &mut x, p.at.end);
        }
        let has_strips = lines.iter().flat_map(|n| &n.frags).any(|f| f.strip.is_some());
        Laid { resume:None, has_strips, key, lines, w: most.ceil(), h: y.ceil() }
    }
    // GPUI measures neighboring list items before they have paint bounds.
    // An unseen paragraph starts at phase zero. draw() rechecks the actual
    // phase on entry, including fractional bubble and centered offsets.
    pub fn prepare_edge(&self, above: bool, window: &mut Window, cx: &App) {
        if self.seen == frame() { return }
        let Some(cache) = cx.try_global::<crate::strips::Cache>() else { return };
        let laid = self.laid.borrow();
        let Some(l) = laid.as_ref().filter(|l| l.has_strips && l.key.scale == window.scale_factor()) else { return };
        for i in 0..l.lines.len().min(3) {
            let n = if above { l.lines.len() - 1 - i } else { i };
            l.lines[n].prepare(self.bounds, window, cache);
        }
    }

    pub fn reading_line(&self, y: Pixels) -> Option<(usize, Pixels)> {
        let laid = self.laid.borrow();
        let lines = &laid.as_ref()?.lines;
        let i = lines.partition_point(|l| self.bounds.top() + px(l.top+l.h) <= y);
        let l = lines.get(i)?;
        Some((l.at.start, self.bounds.top()+px(l.top)))
    }
    pub fn line_top(&self, byte: usize) -> Option<Pixels> {
        let laid = self.laid.borrow();
        let lines = &laid.as_ref()?.lines;
        let i = lines.partition_point(|l| l.at.start <= byte);
        Some(self.bounds.top()+px(lines.get(i.saturating_sub(1))?.top))
    }
    pub fn discard_layout(&self) { self.laid.borrow_mut().take(); }
    pub fn index(&self, p: Point<Pixels>) -> usize {
        let laid = self.laid.borrow();
        let Some(l) = laid.as_ref() else { return 0 };
        let (x, y) = (f32::from(p.x - self.bounds.origin.x), f32::from(p.y - self.bounds.origin.y));
        let Some(line) = l.lines.iter().find(|n| y < n.top + n.h).or(l.lines.last()) else { return 0 };
        if y < 0. { return 0; }
        if y > l.h { return self.plain.len(); }
        let x = x - line.dx(self.bounds.size.width.into());
        for f in &line.frags {
            if x < f.x + f.w { return match &f.ink { Ink::Text(t) => f.at.start + t.closest_index_for_x(px((x - f.x).max(0.))).min(f.at.len()), Ink::Math(_) => if x < f.x + f.w / 2. { f.at.start } else { f.at.end } }; }
        }
        line.frags.last().map_or(line.at.end, |f| f.at.end)
    }
    fn link(&self, p: Point<Pixels>) -> Option<String> {
        let laid = self.laid.borrow();
        let (x, y) = (f32::from(p.x - self.bounds.origin.x), f32::from(p.y - self.bounds.origin.y));
        let line = laid.as_ref()?.lines.iter().find(|n| (n.top..n.top + n.h).contains(&y))?;
        let x = x - line.dx(self.bounds.size.width.into());
        let f = line.frags.iter().find(|f| (f.x..f.x + f.w).contains(&x))?;
        self.paras.iter().flat_map(|p| &p.runs).find(|r| r.at.start <= f.at.start && f.at.end <= r.at.end && r.at.end > f.at.start).and_then(|r| if let Kind::Text(f) = &r.kind { f.link.clone() } else { None })
    }
}

struct Show(Entity<Rich>);
impl Element for Show {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;
    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }
    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, _: &mut App) -> (LayoutId, ()) {
        let me = self.0.clone();
        (window.request_measured_layout(Style::default(), move |known, room, window, cx| {
            let w = known.width.map(f32::from).unwrap_or(match room.width { AvailableSpace::Definite(w) => w.into(), AvailableSpace::MinContent => 40., _ => 1e5 });
            let r = me.read(cx);
            let (width,height) = r.measure(w,window,cx);
            size(known.width.unwrap_or(px(width.min(w))),px(height))
        }), ())
    }
    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, b: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) -> Hitbox {
        let w = f32::from(b.size.width);
        let r = self.0.read(cx);
        let fits = r.laid.borrow().as_ref().is_some_and(|l| l.key.scale == window.scale_factor() && l.w <= w + 1. && w <= l.key.room + 1.);
        if !fits { r.measure(w + 1., window, cx); }
        self.0.update(cx, |r, _| { r.bounds = b; r.seen = frame() });
        window.insert_hitbox(b, HitboxBehavior::Normal)
    }
    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, b: Bounds<Pixels>, _: &mut (), hit: &mut Hitbox, window: &mut Window, cx: &mut App) {
        let r = self.0.read(cx);
        let clip = window.content_mask().bounds;
        let cache = cx.try_global::<crate::strips::Cache>();
        // Visible items can contain hundreds of paragraphs. Prime a narrow
        // band on either edge, including whole offscreen child paragraphs.
        if let Some(cache) = cache && let Some(l) = r.laid.borrow().as_ref() && l.has_strips {
            let top = f32::from(clip.top() - b.top()) - 3.;
            let bottom = f32::from(clip.bottom() - b.top()) + 3.;
            if top <= l.h + 240. && bottom >= -240. {
                let first = l.lines.partition_point(|n| n.top + n.h < top);
                let last = l.lines.partition_point(|n| n.top <= bottom);
                let above = l.lines[..first].iter().rev().take_while(|n| n.top + n.h >= top - 240.);
                let below = l.lines[last..].iter().take_while(|n| n.top <= bottom + 240.);
                for n in above.chain(below) { n.prepare(b, window, cache) }
            }
        }
        if !clip.intersects(&b) && !r.picking { return }
        let still = r.still;
        if !still { window.set_cursor_style(if r.hover { CursorStyle::PointingHand } else { CursorStyle::IBeam }, hit) }
        let (sel, laid, t) = (if r.lit || r.focus.is_focused(window) { r.chosen() } else { 0..0 }, r.laid.clone(), theme(cx));
        let color = r.color(cx);
        if let Some(l) = laid.borrow().as_ref() {
            let start = f32::from(clip.top() - b.top()) - 3.;
            let end = f32::from(clip.bottom() - b.top()) + 3.;
            let first = l.lines.partition_point(|n| n.top + n.h < start);
            for n in l.lines[first..].iter().take_while(|n| n.top <= end) {
                let dx = n.dx(b.size.width.into());
                let at = |x: f32, y: f32| b.origin + point(px(x + dx), px(y));
                for f in n.frags.iter().filter(|f| f.code) { window.paint_quad(fill(Bounds::new(at(f.x - 2., n.top + n.h * 0.12), size(px(f.w + 4.), px(n.h * 0.76))), t.line.opacity(0.6)).corner_radii(px(4.))) }
                for f in n.frags.iter().filter(|f| f.at.start < sel.end && f.at.end > sel.start) {
                    let (a, z) = match &f.ink { Ink::Text(s) => (f32::from(s.x_for_index(sel.start.max(f.at.start) - f.at.start)), f32::from(s.x_for_index(sel.end.min(f.at.end) - f.at.start))), Ink::Math(_) => (0., f.w) };
                    window.paint_quad(fill(Bounds::new(at(f.x + a, n.top), size(px(z - a), px(n.h))), t.accent.opacity(0.26)));
                }
                for f in &n.frags {
                    match &f.ink {
                        Ink::Text(s) => {
                            let base = at(f.x, n.base);
                            if let Some(strip) = &f.strip && let Some(cache) = cx.try_global::<crate::strips::Cache>()
                                && strip.draw(s, base, window, cache, false) { continue }
                            s.paint(base - point(px(0.), s.ascent), s.ascent + s.descent, TextAlign::Left, None, window, cx).ok();
                        }
                        Ink::Math(c) => c.paint(at(f.x, n.base), color, window, cx),
                    }
                }
            }
        }
        if still { return; }
        let (me, hit) = (self.0.clone(), hit.clone());
        let over = hit.clone();
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left || !hit.is_hovered(window) { return; }
            cx.set_global(Grab(Some((window.window_handle().window_id(),me.downgrade()))));
            me.update(cx, |r, cx| {
                window.focus(&r.focus, cx);
                let k = r.index(ev.position);
                r.picking = ev.click_count == 1;
                r.sel = match ev.click_count {
                    2 => { let w = word_in(&r.plain, k); (w.start, w.end) }
                    n if n > 2 => r.paras.iter().find(|p| k <= p.at.end).map_or((0, 0), |p| (p.at.start, p.at.end)),
                    _ if ev.modifiers.shift => (r.sel.0, k),
                    _ => (k, k),
                };
                cx.notify()
            });
            window.prevent_default();
            cx.stop_propagation();
        });
        let me = self.0.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble { return; }
            if me.read(cx).picking { me.update(cx, |r, cx| { r.sel.1 = r.index(ev.position); cx.notify() }) }
            let h = over.is_hovered(window) && me.read(cx).link(ev.position).is_some();
            if h != me.read(cx).hover { me.update(cx, |r, cx| { r.hover = h; cx.notify() }) }
        });
        let me = self.0.clone();
        window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| if phase == DispatchPhase::Bubble && me.read(cx).picking {
            let go = me.update(cx, |r, _| { r.picking = false; if r.sel.0 == r.sel.1 { r.link(ev.position) } else { None } });
            if let Some(u) = go.filter(|u| u.starts_with("https://") || u.starts_with("http://")) { cx.open_url(&u) }
        });
    }
}
impl Render for Rich {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let d = div().id(("e", cx.entity_id())).when(self.mid, |d| d.w_full());
        if self.still { return d.child(Show(cx.entity())); }
        d.key_context("Rich").track_focus(&self.focus).role(Role::Paragraph).aria_label(self.plain.clone())
            .on_action(cx.listener(|r, _: &Copy, _, cx| { if r.lit { return cx.propagate(); } let s = r.chosen(); if !s.is_empty() { cx.write_to_clipboard(ClipboardItem::new_string(r.plain[s].into())) } }))
            .on_action(cx.listener(|r, _: &SelectAll, _, cx| { r.sel = (0, r.plain.len()); cx.notify() }))
            .child(Show(cx.entity()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn kinds(s: &str) -> String { parse(s, true).1.iter().flat_map(|p| &p.runs).map(|r| match r.kind { Kind::Text(Face { bold: true, .. }) => 'b', Kind::Text(_) => 't', Kind::Math { big: true, .. } => 'M', _ => 'm' }).collect() }
    #[core::prelude::v1::test]
    fn finds_marks() {
        assert_eq!(kinds("写成 $x^2$，**很重要**。"), "tmtbt");
        assert_eq!(kinds("一杯 $5，两杯 $10"), "t");
        assert_eq!(kinds("$$y=ax^2$$"), "M");
        assert_eq!(kinds("坏的 $\\foo{x}$ 照原文"), "ttt");
        assert_eq!(kinds("a ** b * c $ d"), "t");
        assert_eq!(parse("**照抄** $x$", false).1[0].runs.len(), 1);
        for s in ["", "\n", "**", "$", "$$", "$$$$", "****", "$$x", "\n\n$$"] { parse(s, true); }
    }
    #[core::prelude::v1::test]
    fn advances_match_first_glyph_at_or_after_each_byte() {
        for indices in [vec![], vec![0,3,6], vec![0,0,3,5], vec![5,3,1], vec![0,3,1,5]] {
            let glyphs: Vec<_> = indices.iter().enumerate().map(|(k,&i)| (i,px(k as f32 * 5.))).collect();
            let result = advances(9,px(90.),glyphs.iter().copied());
            for (n,&x) in result.iter().enumerate() {
                assert_eq!(x, glyphs.iter().find(|g|g.0 >= n).map_or(px(90.),|g|g.1));
            }
        }
    }
    #[core::prelude::v1::test]
    fn copies_source() { assert_eq!(parse("**粗** $x$\n尾", true).0, "粗 $x$\n尾"); }
    #[core::prelude::v1::test]
    fn punctuation_stays() { assert!(!breaks('字', '，')); assert!(!breaks('（', '字')); assert!(breaks('字', '字')); assert!(!breaks('a', 'b')); assert!(breaks(' ', 'b')); }
}
