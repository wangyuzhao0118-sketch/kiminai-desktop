//! 看 PDF：用 macOS 自带的 CoreGraphics，一页一页画成图。画图都在另一条线上，不卡界面。
use crate::{input::Copy, theme::theme, ui, words::{self, Ask, Got, Spot}};
use futures::StreamExt;
use gpui::{prelude::*, *};
use std::{collections::HashMap, ffi::c_void, path::PathBuf, sync::{Arc, mpsc}};

pub type Ref = *mut c_void;
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Turn { a: f64, b: f64, c: f64, d: f64, x: f64, y: f64 }
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" { fn CFURLCreateFromFileSystemRepresentation(a: Ref, p: *const u8, n: isize, dir: u8) -> Ref; fn CFRelease(x: Ref); }
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPDFDocumentCreateWithURL(u: Ref) -> Ref; fn CGPDFDocumentIsUnlocked(d: Ref) -> bool; fn CGPDFDocumentGetNumberOfPages(d: Ref) -> usize; fn CGPDFDocumentGetPage(d: Ref, n: usize) -> Ref; fn CGPDFDocumentRelease(d: Ref);
    fn CGPDFPageGetBoxRect(p: Ref, b: i32) -> Rect; fn CGPDFPageGetRotationAngle(p: Ref) -> i32; fn CGPDFPageGetDrawingTransform(p: Ref, b: i32, r: Rect, turn: i32, keep: bool) -> Turn;
    fn CGColorSpaceCreateDeviceRGB() -> Ref; fn CGColorSpaceRelease(c: Ref);
    fn CGBitmapContextCreate(data: *mut u8, w: usize, h: usize, bits: usize, row: usize, c: Ref, info: u32) -> Ref; fn CGContextRelease(c: Ref);
    fn CGContextSetRGBFillColor(c: Ref, r: f64, g: f64, b: f64, a: f64); fn CGContextFillRect(c: Ref, r: Rect); fn CGContextScaleCTM(c: Ref, x: f64, y: f64); fn CGContextConcatCTM(c: Ref, t: Turn); fn CGContextClipToRect(c: Ref, r: Rect); fn CGContextDrawPDFPage(c: Ref, p: Ref);
}
const CROP: i32 = 1;
impl Turn {
    pub fn to(&self, x: f64, y: f64) -> (f32, f32) { ((self.a * x + self.c * y + self.x) as f32, (self.b * x + self.d * y + self.y) as f32) }
    pub fn back(&self, x: f32, y: f32) -> (f64, f64) { let k = self.a * self.d - self.b * self.c; let (x, y) = (x as f64 - self.x, y as f64 - self.y); if k == 0. { (0., 0.) } else { ((self.d * x - self.c * y) / k, (self.a * y - self.b * x) / k) } }
}
/// 路径变成系统用的地址，用完要 release
pub fn url(p: &std::path::Path) -> Option<Ref> { use std::os::unix::ffi::OsStrExt; let b = p.as_os_str().as_bytes(); let u = unsafe { CFURLCreateFromFileSystemRepresentation(std::ptr::null_mut(), b.as_ptr(), b.len() as isize, 0) }; (!u.is_null()).then_some(u) }
pub unsafe fn release(x: Ref) { unsafe { CFRelease(x) } }
/// 一页显示出来的宽和高，横放的已经转过来
pub unsafe fn size_of(p: Ref) -> (f32, f32) {
    let (r, turned) = unsafe { (CGPDFPageGetBoxRect(p, CROP), CGPDFPageGetRotationAngle(p) % 180 != 0) };
    let (w, h) = (r.w.abs().clamp(1., 2e4) as f32, r.h.abs().clamp(1., 2e4) as f32);
    if turned { (h, w) } else { (w, h) }
}
/// 从 PDF 里的位置到显示出来的位置，从左下角量
pub unsafe fn turn(p: Ref, (w, h): (f32, f32)) -> Turn { unsafe { CGPDFPageGetDrawingTransform(p, CROP, Rect { x: 0., y: 0., w: w as f64, h: h as f64 }, 0, true) } }

struct Book(Ref);
impl Drop for Book { fn drop(&mut self) { unsafe { CGPDFDocumentRelease(self.0) } } }
impl Book {
    fn open(p: &std::path::Path) -> Result<Book, String> {
        // SAFETY: 创建出来的对象都在这里或 Drop 里释放
        unsafe {
            let u = url(p).ok_or("打不开这个 PDF")?;
            let d = CGPDFDocumentCreateWithURL(u); CFRelease(u);
            if d.is_null() { return Err("打不开这个 PDF，可能没传完整".into()); }
            let d = Book(d);
            if !CGPDFDocumentIsUnlocked(d.0) { return Err("这个 PDF 有密码，用其他软件打开".into()); }
            if CGPDFDocumentGetNumberOfPages(d.0) == 0 { return Err("这个 PDF 没有内容".into()); }
            Ok(d)
        }
    }
    /// 每一页的宽和高，横放的页已经转过来
    fn sizes(&self) -> Vec<(f32, f32)> {
        (1..=unsafe { CGPDFDocumentGetNumberOfPages(self.0) }).map(|n| unsafe {
            let p = CGPDFDocumentGetPage(self.0, n);
            if p.is_null() { return (595., 842.); }
            size_of(p)
        }).collect()
    }
    fn draw(&self, n: usize, (pw, ph): (f32, f32), wide: u32) -> Option<(u32, u32, Vec<u8>)> {
        // 一页最多 1600 万个点，别把内存吃光
        let k = (wide as f64 / pw as f64).min((16e6 / (pw as f64 * ph as f64)).sqrt());
        let (w, h) = (((pw as f64 * k).round() as usize).max(1), ((ph as f64 * k).round() as usize).max(1));
        let mut data = vec![255u8; w * h * 4];
        // SAFETY: data 比 ctx 活得久，大小正好是 w*h*4；8194 是 BGRA、预乘透明度
        unsafe {
            let p = CGPDFDocumentGetPage(self.0, n + 1);
            if p.is_null() { return None; }
            let c = CGColorSpaceCreateDeviceRGB();
            let g = CGBitmapContextCreate(data.as_mut_ptr(), w, h, 8, w * 4, c, 8194);
            CGColorSpaceRelease(c);
            if g.is_null() { return None; }
            CGContextSetRGBFillColor(g, 1., 1., 1., 1.); CGContextFillRect(g, Rect { x: 0., y: 0., w: w as f64, h: h as f64 });
            CGContextScaleCTM(g, w as f64 / pw as f64, h as f64 / ph as f64);
            CGContextConcatCTM(g, turn(p, (pw, ph)));
            CGContextClipToRect(g, CGPDFPageGetBoxRect(p, CROP));
            CGContextDrawPDFPage(g, p); CGContextRelease(g);
        }
        Some((w as u32, h as u32, data))
    }
}
/// 选好了一段字；at 是松开鼠标的地方，blank 是这一页没有字
pub struct Picked { pub text: String, pub pages: (usize, usize), pub at: Point<Pixels>, pub blank: bool }
impl EventEmitter<Picked> for Pdf {}
enum Out { Sizes(Vec<(f32, f32)>), Page(usize, u32, Option<Arc<RenderImage>>), Bad(String) }

pub struct Pdf { sizes: Vec<(f32, f32)>, list: ListState, zoom: f32, pics: HashMap<usize, (u32, Arc<RenderImage>)>, asked: HashMap<usize, u32>, ask: mpsc::Sender<(usize, u32)>, pub bad: Option<String>, room: f32,
    focus: FocusHandle, words: mpsc::Sender<Ask>, spots: HashMap<usize, Bounds<Pixels>>, from: Option<Spot>, end: Point<Pixels>, moved: bool, got: Got }
impl Pdf {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let (ask, todo) = mpsc::channel::<(usize, u32)>();
        let (out, mut got) = futures::channel::mpsc::unbounded();
        let file = path.clone();
        std::thread::spawn(move || {
            let b = match Book::open(&path) { Ok(b) => b, Err(e) => { out.unbounded_send(Out::Bad(e)).ok(); return; } };
            let sizes = b.sizes();
            if out.unbounded_send(Out::Sizes(sizes.clone())).is_err() { return; }
            for (n, w) in todo { // Pdf 关掉后 ask 没了，这里自己结束
                let i = b.draw(n, sizes[n], w).and_then(|(w, h, d)| image::RgbaImage::from_raw(w, h, d)).map(|i| Arc::new(RenderImage::new(vec![image::Frame::new(i)])));
                if out.unbounded_send(Out::Page(n, w, i)).is_err() { return; }
            }
        });
        cx.spawn(async move |me, cx| while let Some(o) = got.next().await {
            if me.update(cx, |p: &mut Pdf, cx| {
                match o {
                    Out::Sizes(s) => { p.list.reset(s.len()); p.sizes = s }
                    Out::Bad(e) => p.bad = Some(e),
                    Out::Page(n, w, i) => {
                        p.asked.remove(&n);
                        if let Some(i) = i && let Some(old) = p.pics.insert(n, (w, i)) { cx.drop_image(old.1, None) }
                        // 只留附近几页
                        let top = p.list.logical_scroll_top().item_ix;
                        let far: Vec<usize> = p.pics.keys().copied().filter(|k| k.abs_diff(top) > 8).collect();
                        for k in far { if let Some(o) = p.pics.remove(&k) { cx.drop_image(o.1, None) } }
                    }
                }
                cx.notify()
            }).is_err() { return; }
        }).detach();
        let (words, todo) = mpsc::channel();
        let (out, mut got) = futures::channel::mpsc::unbounded();
        std::thread::spawn(move || words::work(file, todo, out));
        cx.spawn(async move |me, cx| while let Some(g) = got.next().await {
            if me.update(cx, |p: &mut Pdf, cx| {
                if p.from.is_none() && !g.last { return; }
                if g.last && (g.blank || !g.text.trim().is_empty()) { let n = |f: fn(usize, usize) -> usize| g.marks.iter().map(|m| m.0 + 1).reduce(f).unwrap_or(1); cx.emit(Picked { text: g.text.clone(), pages: (n(usize::min), n(usize::max)), at: p.end, blank: g.blank }) }
                p.got = g; cx.notify()
            }).is_err() { return; }
        }).detach();
        cx.on_release(|p, cx| for (_, (_, i)) in p.pics.drain() { cx.drop_image(i, None) }).detach();
        let list = ListState::new(0, ListAlignment::Top, px(600.));
        let me = cx.weak_entity();
        list.set_scroll_handler(move |_, _, cx| { me.update(cx, |_, cx| cx.notify()).ok(); });
        Pdf { sizes: vec![], list, zoom: 1., pics: HashMap::new(), asked: HashMap::new(), ask, bad: None, room: 0., focus: cx.focus_handle(), words, spots: HashMap::new(), from: None, end: Point::default(), moved: false, got: Got::default() }
    }
    pub fn place(&self) -> String { if self.sizes.is_empty() { String::new() } else { let t = self.list.logical_scroll_top(); let n = self.sizes.len(); format!("第 {} 页，共 {n} 页", (t.item_ix + 1).min(n)) } }
    pub fn bigger(&mut self, k: f32, cx: &mut Context<Self>) { self.zoom = (self.zoom * k).clamp(0.5, 3.); if (self.zoom - 1.).abs() < 0.04 { self.zoom = 1. } self.list.remeasure_items(0..self.sizes.len()); cx.notify() }
    pub fn turn(&mut self, k: f32, cx: &mut Context<Self>) { self.list.scroll_by(self.list.viewport_bounds().size.height * k); cx.notify() }
    /// 鼠标在哪一页的哪里；在两页之间就算离得近的那页
    fn spot(&self, p: Point<Pixels>) -> Option<Spot> {
        let away = |b: &Bounds<Pixels>| f32::from((b.top() - p.y).max(p.y - b.bottom()).max(px(0.)));
        let (n, b) = self.spots.iter().min_by(|a, b| away(a.1).total_cmp(&away(b.1)))?;
        let (w, h) = *self.sizes.get(*n)?; let k = w / f32::from(b.size.width).max(1.);
        Some((*n, (f32::from(p.x - b.left()) * k).clamp(0., w), (f32::from(p.y - b.top()) * k).clamp(0., h)))
    }
    fn down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.from = self.spot(ev.position); self.end = ev.position; self.moved = false; self.got = Got::default(); cx.notify();
        if let Some(a) = self.from.filter(|_| ev.click_count > 1) { self.from = None; self.words.send(Ask { from: a, to: a, clicks: ev.click_count, last: true }).ok(); }
    }
    fn drag(&mut self, at: Point<Pixels>, last: bool) {
        let (Some(a), Some(b)) = (self.from, self.spot(at)) else { return };
        let d = at - self.end;
        if !self.moved && f32::from(d.x).abs() + f32::from(d.y).abs() < 3. { if last { self.from = None } return; }
        self.moved = true; self.end = at;
        self.words.send(Ask { from: a, to: b, clicks: 1, last }).ok();
        if last { self.from = None }
    }
    fn page(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let Some(&(pw, ph)) = self.sizes.get(n) else { return div().into_any_element() };
        let w = (self.room * self.zoom).max(120.);
        let want = (w * window.scale_factor()).round() as u32;
        // 图和现在的大小不一样就重画；画好之前先用旧的
        if self.pics.get(&n).is_none_or(|p| p.0 != want) && !self.asked.contains_key(&n) { self.asked.insert(n, want); self.ask.send((n, want)).ok(); }
        let (me, k) = (cx.entity(), w / pw);
        let marks: Vec<[f32; 4]> = self.got.marks.iter().filter(|m| m.0 == n).map(|m| m.1).collect();
        let over = canvas({ let me = me.clone(); move |b, window, cx| { me.update(cx, |p, _| p.spots.insert(n, b)); window.insert_hitbox(b, HitboxBehavior::Normal) } }, move |b, hit, window, _| {
            window.set_cursor_style(CursorStyle::IBeam, &hit);
            for [x, y, w, h] in marks { window.paint_quad(fill(Bounds::new(b.origin + point(px(x * k), px(y * k)), size(px(w * k), px(h * k))), rgba(0x6450d244))) }
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left && hit.is_hovered(window) { me.update(cx, |p, cx| p.down(ev, window, cx)); window.prevent_default(); cx.stop_propagation() });
        }).absolute().inset_0();
        div().w_full().pt(px(if n == 0 { 14. } else { 0. })).pb(px(14.)).flex().justify_center().child(div().relative().flex_none().w(px(w)).h(px(w * ph / pw)).bg(white()).border_1().border_color(t.line).overflow_hidden().children(self.pics.get(&n).map(|p| img(p.1.clone()).size_full().object_fit(ObjectFit::Fill))).child(over)).into_any_element()
    }
}
impl Render for Pdf {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let room = (ui::room(true) - 32.).max(200.);
        if (room - self.room).abs() > 0.5 { self.room = room; self.list.remeasure_items(0..self.sizes.len()) }
        self.spots.clear();
        let me = cx.entity();
        let body = div().id("pdf").key_context("Rich").track_focus(&self.focus).on_action(cx.listener(|p, _: &Copy, _, cx| if !p.got.text.is_empty() { cx.write_to_clipboard(ClipboardItem::new_string(p.got.text.clone())) })).size_full().overflow_x_scroll().restrict_scroll_to_axis();
        if let Some(b) = &self.bad { return body.flex().items_center().justify_center().text_color(t.soft).child(b.clone()); }
        if self.sizes.is_empty() { return body.flex().items_center().justify_center().text_color(t.soft).child("正在打开…"); }
        body.child(div().h_full().w(px((room * self.zoom + 32.).max(room + 32.))).child(list(self.list.clone(), cx.processor(|p, n, window, cx| p.page(n, window, cx))).size_full()))
            .when(self.from.is_some(), |d| d.child(canvas(|_, _, _| (), move |_, _, window, cx| {
                let _ = &cx; let m = me.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| if phase == DispatchPhase::Bubble { m.update(cx, |p, _| p.drag(ev.position, false)) });
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| if phase == DispatchPhase::Bubble { me.update(cx, |p, cx| { p.drag(ev.position, true); cx.notify() }) });
            }).absolute().size_0()))
    }
}

#[cfg(test)]
/// 自己写一个最小的两页 PDF：第二页转了 90 度
pub fn sample(ink: &str) -> Vec<u8> {
    let objs = [
        "<</Type/Catalog/Pages 2 0 R>>".to_string(), "<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>".into(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 200]/Resources<</Font<</F1<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>>>/Contents 5 0 R>>".into(), "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 200]/Rotate 90/Resources<</Font<</F1<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>>>/Contents 5 0 R>>".into(),
        format!("<</Length {}>>stream\n{ink}\nendstream", ink.len()),
    ];
    let (mut s, mut at) = ("%PDF-1.4\n".to_string(), vec![]);
    for (i, o) in objs.iter().enumerate() { at.push(s.len()); s += &format!("{} 0 obj{o}endobj\n", i + 1) }
    let x = s.len(); s += "xref\n0 6\n0000000000 65535 f \n"; for a in at { s += &format!("{a:010} 00000 n \n") }
    s += &format!("trailer<</Size 6/Root 1 0 R>>\nstartxref\n{x}\n%%EOF"); s.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[core::prelude::v1::test]
    fn draws_pages() {
        let d = std::env::temp_dir().join(format!("kimi-pdf-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
        let p = d.join("小测试.pdf"); std::fs::write(&p, sample("0 0 1 rg 0 0 100 50 re f")).unwrap();
        let b = Book::open(&p).unwrap();
        let s = b.sizes(); assert_eq!(s, vec![(100., 200.), (200., 100.)]);
        let (w, h, d1) = b.draw(0, s[0], 200).unwrap(); assert_eq!((w, h), (200, 400));
        let at = |d: &[u8], w: u32, x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; [d[i], d[i + 1], d[i + 2]] };
        assert_eq!(at(&d1, 200, 100, 390), [255, 0, 0]); // 蓝色，按 BGR 排，在页面底部
        assert_eq!(at(&d1, 200, 100, 10), [255, 255, 255]);
        let (w, h, d2) = b.draw(1, s[1], 400).unwrap(); assert_eq!((w, h), (400, 200));
        assert_eq!(at(&d2, 400, 10, 100), [255, 0, 0]); // 顺时针转 90 度，底部到了左边
        assert_eq!(at(&d2, 400, 390, 100), [255, 255, 255]);
        std::fs::write(&p, b"%PDF-1.4 bad").unwrap(); assert!(Book::open(&p).is_err());
        std::fs::remove_dir_all(d).ok();
    }
}
