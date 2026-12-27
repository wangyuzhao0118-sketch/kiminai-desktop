//! 公式排版：量好每一块的宽和高低，再画。尺寸从基线算起，照手机 App 的 TexView.kt。
use crate::tex::{Look, Mx, underneath};
use gpui::{App, FontStyle, FontWeight, Hsla, PathBuilder, Pixels, Point, ShapedLine, TextAlign, TextRun, Window, font, point, px};

#[derive(Clone, Copy)]
enum Seg { Move(f32, f32), Line(f32, f32), Quad(f32, f32, f32, f32), Cubic(f32, f32, f32, f32, f32, f32) }
#[derive(Clone)]
enum Ink { Text(ShapedLine), Pen(Vec<Seg>, f32), Dot(f32) }
/// 画的东西都带着相对左边和基线的位置
#[derive(Clone, Default)]
pub struct Cell { pub w: f32, pub up: f32, pub down: f32, ink: Vec<(f32, f32, Ink)> }

impl Cell {
    fn new(w: f32, up: f32, down: f32) -> Self { Cell { w, up, down, ink: vec![] } }
    fn put(&mut self, b: Cell, x: f32, y: f32) { self.ink.extend(b.ink.into_iter().map(|(a, c, i)| (a + x, c + y, i))); }
    fn pen(&mut self, s: Vec<Seg>, w: f32) { self.ink.push((0., 0., Ink::Pen(s, w))); }
    fn rule(&mut self, x: f32, y: f32, w: f32, pen: f32) { self.pen(vec![Seg::Move(x, y), Seg::Line(x + w, y)], pen); }
    fn row(l: Vec<Cell>) -> Cell {
        let mut r = Cell::default();
        for b in l { let (x, w) = (r.w, b.w); r.up = r.up.max(b.up); r.down = r.down.max(b.down); r.put(b, x, 0.); r.w += w; }
        r
    }
    pub fn paint(&self, at: Point<Pixels>, color: Hsla, window: &mut Window, cx: &mut App) {
        let p = |x: f32, y: f32| point(at.x + px(x), at.y + px(y));
        for (x, y, ink) in &self.ink {
            match ink {
                Ink::Text(l) => {
                    // Math symbols are undecorated, pre-positioned runs. Use
                    // the glyph atlas directly for single-symbol cells.
                    let base = p(*x, *y);
                    if let [run] = l.runs.as_slice() && let [g] = &run.glyphs[..]
                        && !g.is_emoji {
                        window.paint_glyph(base + g.position, run.font_id, g.id, l.font_size, color).ok();
                    } else {
                        let h = l.ascent + l.descent;
                        l.paint(base - point(px(0.), l.ascent), h, TextAlign::Left, None, window, cx).ok();
                    }
                }
                Ink::Dot(r) => { let c = p(x - r, y - r); window.paint_quad(gpui::fill(gpui::Bounds::new(c, gpui::size(px(r * 2.), px(r * 2.))), color).corner_radii(px(*r))); }
                Ink::Pen(s, w) => {
                    let mut b = PathBuilder::stroke(px(*w));
                    for g in s { match *g {
                        Seg::Move(a, c) => b.move_to(p(x + a, y + c)),
                        Seg::Line(a, c) => b.line_to(p(x + a, y + c)),
                        Seg::Quad(k, l, a, c) => b.curve_to(p(x + a, y + c), p(x + k, y + l)),
                        Seg::Cubic(k, l, m, n, a, c) => b.cubic_bezier_to(p(x + a, y + c), p(x + k, y + l), p(x + m, y + n)),
                    } }
                    if let Ok(path) = b.build() { window.paint_path(path, color); }
                }
            }
        }
    }
}

pub struct Setter<'a> { pub window: &'a Window, pub color: Hsla, pub least: f32 }
impl Setter<'_> {
    fn word(&self, s: &str, look: Look, e: f32, grow: f32, big: bool) -> Cell {
        if s.trim().is_empty() {
            return Cell::new(s.chars().map(|c| match c { '\u{2003}' => 1., '\u{2009}' => 0.17, _ => 0.25 }).sum::<f32>() * e, 0., 0.);
        }
        let han = s.chars().any(|c| (0x2E80..0xFFF0).contains(&(c as u32)));
        let mut f = font(if han { ".SystemUIFont" } else if big { "STIX Two Math" } else { "STIX Two Text" });
        if look == Look::Italic { f.style = FontStyle::Italic }
        if look == Look::Bold { f.weight = FontWeight::BOLD }
        let run = TextRun { len: s.len(), font: f, color: self.color, background_color: None, underline: None, strikethrough: None };
        let l = self.window.text_system().shape_line(s.to_string().into(), px(e * grow), &[run], None);
        let lean = if look == Look::Italic { 0.03 * e } else { 0. };
        let drop = if grow > 1. { 0.26 * e * (grow - 1.) } else { 0. }; // 大号的求和号往下挪，对着中线
        let mut c = Cell::new(f32::from(l.width()) + lean, 0.76 * e * grow - drop, 0.22 * e * grow + drop);
        c.ink.push((0., drop, Ink::Text(l)));
        c
    }
    /// e：字号；big：单独一行，分数和求和号用大的；tiny：在上下标里，加减号两边不留空
    pub fn cell(&self, t: &Mx, e: f32, big: bool, tiny: bool) -> Cell {
        let (axis, pen) = (0.27 * e, (0.05 * e).max(0.9));
        match t {
            Mx::Word(s, look) => self.word(s, *look, e, 1., false),
            Mx::Op(s, gap) => {
                let b = self.word(s, Look::Plain, e, 1., true);
                let side = if tiny { 0. } else { match gap { 2 => 0.2, 3 => 0.27, _ => 0. } } * e;
                let mut c = Cell::new(b.w + 2. * side + if *gap == 1 { 0.18 * e } else { 0. }, b.up, b.down);
                c.put(b, side, 0.);
                c
            }
            Mx::Big(s, _) => self.word(s, Look::Plain, e, if big { 1.5 } else { 1.15 }, true),
            Mx::Group(l) => Cell::row(l.iter().enumerate().map(|(k, x)| {
                let sign = matches!(x, Mx::Op(s, 2) if "+−∗±".contains(s.as_str())) && (k == 0 || matches!(&l[k - 1], Mx::Op(p, g) if *g > 0 || p == "(" || p == "["));
                match x { Mx::Op(s, _) if sign => self.cell(&Mx::Op(s.clone(), 0), e, big, tiny), x => self.cell(x, e, big, tiny) } // 负号不是减号
            }).collect()),
            Mx::Frac(a, b, line) => {
                let s = if big { e } else { (e * 0.8).max(self.least) };
                let (a, b) = (self.cell(a, s, false, tiny), self.cell(b, s, false, tiny));
                let (w, g, x) = (a.w.max(b.w) + 0.3 * e, 0.12 * e, 0.06 * e);
                let mut c = Cell::new(w + 0.12 * e, axis + g + a.down + a.up, g + b.up + b.down - axis);
                if *line { c.rule(x, -axis, w, pen) }
                let (ax, ay, bx, by) = (x + (w - a.w) / 2., -axis - g - a.down, x + (w - b.w) / 2., -axis + g + b.up);
                c.put(a, ax, ay);
                c.put(b, bx, by);
                c
            }
            Mx::Root(a, n) => {
                let a = self.cell(a, e, big, tiny);
                let n = n.as_ref().map(|n| self.cell(n, (e * 0.55).max(self.least * 0.85), false, true));
                let h = 0.55 * e;
                let lead = n.as_ref().map_or(0., |n| (n.w - h * 0.55).max(0.));
                let top = a.up + 0.12 * e;
                let mut c = Cell::new(lead + h + a.w + 0.1 * e, (top + pen).max(n.as_ref().map_or(0., |n| top * 0.5 + n.up + n.down)), a.down);
                let (x, tall) = (lead, top + a.down);
                c.pen(vec![Seg::Move(x + h * 0.1, a.down - tall * 0.42), Seg::Line(x + h * 0.3, a.down - tall * 0.5), Seg::Line(x + h * 0.55, a.down - pen), Seg::Line(x + h * 0.95, -top), Seg::Line(x + h + a.w + 0.06 * e, -top)], pen);
                c.put(a, x + h, 0.);
                if let Some(n) = n { let y = -top * 0.5 - n.down; c.put(n, 0., y) }
                c
            }
            Mx::Script(base, up, down) => {
                let b = self.cell(base, e, big, tiny);
                let s = (e * 0.7).max(self.least);
                let u = up.as_ref().map(|x| self.cell(x, s, false, true));
                let l = down.as_ref().map(|x| self.cell(x, s, false, true));
                let wide = |c: &Option<Cell>| c.as_ref().map_or(0., |c| c.w);
                if big && underneath(base) || matches!(&**base, Mx::Over(k, _) if k.ends_with("brace")) {
                    let (w, g) = (b.w.max(wide(&u)).max(wide(&l)), 0.08 * e);
                    let tall = |c: &Option<Cell>| c.as_ref().map_or(0., |c| c.up + c.down + g);
                    let mut c = Cell::new(w + 0.12 * e, b.up + tall(&u), b.down + tall(&l));
                    let (bw, bu, bd) = (b.w, b.up, b.down);
                    c.put(b, (w - bw) / 2., 0.);
                    if let Some(u) = u { let (x, y) = ((w - u.w) / 2., -bu - g - u.down); c.put(u, x, y) }
                    if let Some(l) = l { let (x, y) = ((w - l.w) / 2., bd + g + l.up); c.put(l, x, y) }
                    return c;
                }
                let mut high = (0.36 * e).max(b.up - 0.42 * e);
                if let Some(u) = &u { high = high.max(u.down + 0.2 * e) }
                let mut low = (0.17 * e).max(b.down - 0.04 * e);
                if let (Some(u), Some(l)) = (&u, &l) { low = low.max(l.up + u.down - high + 0.06 * e) }
                let (g, w, x) = (0.04 * e, wide(&u).max(wide(&l)), b.w + 0.04 * e);
                let mut c = Cell::new(b.w + g + w + 0.04 * e, b.up.max(u.as_ref().map_or(0., |u| high + u.up)), b.down.max(l.as_ref().map_or(0., |l| low + l.down)));
                c.put(b, 0., 0.);
                if let Some(u) = u { c.put(u, x, -high) }
                if let Some(l) = l { c.put(l, x, low) }
                c
            }
            Mx::Fence(l, a, r) => {
                let a = self.cell(a, e, big, tiny);
                if a.up <= 0.95 * e && a.down <= 0.4 * e {
                    let f = |s: &str| self.word(if s.is_empty() { "\u{2009}" } else { s }, Look::Plain, e, 1., true);
                    return Cell::row(vec![f(l), a, f(r)]);
                }
                let half = (a.up - axis).max(a.down + axis) + 0.06 * e;
                let (l, r) = (side(l, half, e, pen), side(r, half, e, pen));
                let mut c = Cell::new(l.w + a.w + r.w, axis + half, half - axis);
                let (x, y) = (l.w, l.w + a.w);
                c.put(l, 0., -axis);
                c.put(a, x, 0.);
                c.put(r, y, -axis);
                c
            }
            Mx::Mat(rows, left) => {
                let g: Vec<Vec<Cell>> = rows.iter().map(|r| r.iter().map(|x| self.cell(x, e, false, tiny)).collect()).collect();
                let n = g.iter().map(Vec::len).max().unwrap_or(0);
                let ws: Vec<f32> = (0..n).map(|k| g.iter().filter_map(|r| r.get(k)).fold(0., |m, c| c.w.max(m))).collect();
                let (gap, lead) = (if *left { 0.35 } else { 0.8 } * e, 0.3 * e);
                let ups: Vec<f32> = g.iter().map(|r| r.iter().fold(0.76 * e, |m, c| c.up.max(m))).collect();
                let downs: Vec<f32> = g.iter().map(|r| r.iter().fold(0.22 * e, |m, c| c.down.max(m))).collect();
                let h = ups.iter().sum::<f32>() + downs.iter().sum::<f32>() + lead * (g.len() as f32 - 1.);
                let mut c = Cell::new(ws.iter().sum::<f32>() + gap * (n as f32 - 1.).max(0.) + 0.2 * e, h / 2. + axis, h / 2. - axis);
                let mut y = -axis - h / 2.;
                for (i, r) in g.into_iter().enumerate() {
                    y += ups[i];
                    let mut x = 0.1 * e;
                    for (k, b) in r.into_iter().enumerate() { let q = if *left { 0. } else { (ws[k] - b.w) / 2. }; c.put(b, x + q, y); x += ws[k] + gap }
                    y += downs[i] + lead;
                }
                c
            }
            Mx::Over(mark, t) => {
                let short = matches!(&**t, Mx::Word(s, _) if s.chars().count() == 1 && "aceimnopqrsuvwxyzαεγηικμνπρστυφχψω".contains(s.as_str()));
                let a = self.cell(t, e, big, tiny);
                let (w, up, down) = (a.w, a.up, a.down);
                let mut c = Cell::new(w, up, down);
                c.put(a, 0., 0.);
                if mark == "underline" || mark == "underbrace" {
                    let y = down + 0.08 * e;
                    c.down = y + if mark == "underbrace" { 0.26 } else { 0.06 } * e;
                    if mark == "underline" { c.rule(0., y, w, pen) } else { c.pen(brace(w, y, 0.2 * e), pen) }
                    return c;
                }
                let top = if short { 0.5 * e } else { up };
                c.up = up.max(top + if mark == "overbrace" { 0.32 } else { 0.24 } * e);
                let (m, h, s) = (w / 2. + 0.03 * e, -top - 0.1 * e, 0.18 * e);
                match mark.as_str() {
                    "bar" => c.rule(0.06 * e, h, w - 0.06 * e, pen),
                    "hat" => c.pen(vec![Seg::Move(m - s, h + 0.03 * e), Seg::Line(m, h - 0.1 * e), Seg::Line(m + s, h + 0.03 * e)], pen),
                    "vec" => { let r = w.max(0.45 * e); c.pen(vec![Seg::Move(0.04 * e, h), Seg::Line(r, h), Seg::Move(r - 0.12 * e, h - 0.09 * e), Seg::Line(r, h), Seg::Line(r - 0.12 * e, h + 0.09 * e)], pen) }
                    "tilde" => c.pen(vec![Seg::Move(m - s, h + 0.03 * e), Seg::Cubic(m - s * 0.4, h - 0.14 * e, m + s * 0.4, h + 0.12 * e, m + s, h - 0.05 * e)], pen),
                    "dot" => c.ink.push((m, h, Ink::Dot(pen * 1.1))),
                    "ddot" => for d in [-0.12, 0.12] { c.ink.push((m + d * e, h, Ink::Dot(pen * 1.1))) },
                    _ => c.pen(brace(w, h + 0.02 * e, -0.2 * e), pen),
                }
                c
            }
        }
    }
}
fn brace(w: f32, y: f32, h: f32) -> Vec<Seg> {
    let (c, k, m) = (w / 2., h.abs() / 2., y + h / 2.);
    vec![Seg::Move(0., y), Seg::Quad(0., m, k, m), Seg::Line(c - k, m), Seg::Quad(c, m, c, y + h), Seg::Quad(c, m, c + k, m), Seg::Line(w - k, m), Seg::Quad(w, m, w, y)]
}
/// 高的括号自己画；纵坐标 0 是正中
fn side(s: &str, half: f32, e: f32, pen: f32) -> Cell {
    let w = match s { "" => 0.1, "|" => 0.28, "‖" => 0.4, "{" | "}" => 0.5, _ => 0.38 } * e;
    let (a, b, t, d) = (w * 0.22, w * 0.78, -half, half);
    let bar = |x: f32| vec![Seg::Move(x, t), Seg::Line(x, d)];
    let p = match s {
        "(" => vec![Seg::Move(b, t), Seg::Cubic(a * 0.6, t * 0.5, a * 0.6, d * 0.5, b, d)],
        ")" => vec![Seg::Move(a, t), Seg::Cubic(b * 1.1, t * 0.5, b * 1.1, d * 0.5, a, d)],
        "[" => vec![Seg::Move(b, t), Seg::Line(a, t), Seg::Line(a, d), Seg::Line(b, d)],
        "]" => vec![Seg::Move(a, t), Seg::Line(b, t), Seg::Line(b, d), Seg::Line(a, d)],
        "⌈" => vec![Seg::Move(b, t), Seg::Line(a, t), Seg::Line(a, d)],
        "⌉" => vec![Seg::Move(a, t), Seg::Line(b, t), Seg::Line(b, d)],
        "⌊" => vec![Seg::Move(a, t), Seg::Line(a, d), Seg::Line(b, d)],
        "⌋" => vec![Seg::Move(b, t), Seg::Line(b, d), Seg::Line(a, d)],
        "|" => bar(w / 2.),
        "‖" => [bar(w * 0.35), bar(w * 0.65)].concat(),
        "⟨" => vec![Seg::Move(b, t), Seg::Line(a, 0.), Seg::Line(b, d)],
        "⟩" => vec![Seg::Move(a, t), Seg::Line(b, 0.), Seg::Line(a, d)],
        "{" | "}" => {
            let (u, v) = if s == "{" { (b, a) } else { (a, b) };
            let (m, k) = (w / 2., (half * 0.4).min(0.35 * e));
            vec![Seg::Move(u, t), Seg::Quad(m, t, m, t + k), Seg::Line(m, -k), Seg::Quad(m, 0., v, 0.), Seg::Quad(m, 0., m, k), Seg::Line(m, d - k), Seg::Quad(m, d, u, d)]
        }
        _ => vec![],
    };
    let mut c = Cell::new(w, half, half);
    c.pen(p, pen * 1.1);
    c
}
