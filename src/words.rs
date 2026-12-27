//! PDF 里选字：用 macOS 自带的 PDFKit 找出两点之间的字和它们的位置。单独一条线，不卡界面，也不和画图的那条抢。
use crate::pdf::{self, Rect, Ref, Turn};
use futures::channel::mpsc::UnboundedSender;
use std::{cell::RefCell, collections::HashMap, ffi::{CStr, c_char}, ops::Range, path::{Path, PathBuf}, rc::Rc, sync::mpsc::Receiver};

/// 第几页，从左上角量的位置（按 PDF 自己的大小）
pub type Spot = (usize, f32, f32);
pub struct Ask { pub from: Spot, pub to: Spot, pub clicks: usize, pub last: bool }
/// marks：每一行在哪一页、左上角和宽高；blank：这一页根本没有字，多半是扫描的
#[derive(Default)]
pub struct Got { pub text: String, pub marks: Vec<(usize, [f32; 4])>, pub blank: bool, pub last: bool }

#[link(name = "objc")]
unsafe extern "C" { fn objc_getClass(n: *const c_char) -> Ref; fn sel_registerName(n: *const c_char) -> Ref; fn objc_msgSend(); fn objc_autoreleasePoolPush() -> Ref; fn objc_autoreleasePoolPop(p: Ref); }
#[link(name = "PDFKit", kind = "framework")]
unsafe extern "C" {}
#[repr(C)] #[derive(Clone, Copy)] struct At { x: f64, y: f64 }
#[repr(C)] #[derive(Clone, Copy)] struct Span { at: usize, len: usize }
/// 按方法声明的参数和返回值调用；对象是空的就得到 0
macro_rules! send { ($o:expr, $n:literal, ($($t:ty: $a:expr),*) -> $r:ty) => {{ let f: extern "C" fn(Ref, Ref $(, $t)*) -> $r = std::mem::transmute(objc_msgSend as *const ()); f($o, sel($n) $(, $a)*) }} }
unsafe fn sel(n: &CStr) -> Ref { unsafe { sel_registerName(n.as_ptr()) } }

/// 一页的字：utf 是原文，at 是第几个字和它显示出来的框（左上右下）。side：字是竖着排的，横竖对调着记，后面就都当横的算
#[derive(Default)]
struct Sheet { utf: Vec<u16>, at: Vec<(usize, [f32; 4])>, side: bool }
fn swap(b: [f32; 4]) -> [f32; 4] { [b[1], b[0], b[3], b[2]] }
struct Doc(Ref, RefCell<HashMap<usize, Rc<Sheet>>>);
impl Drop for Doc { fn drop(&mut self) { unsafe { send!(self.0, c"release", () -> ()) } } }
impl Doc {
    fn open(p: &Path) -> Option<Doc> {
        // SAFETY: url 用完就放掉；initWithURL: 失败返回空
        unsafe {
            let u = pdf::url(p)?;
            let d = send!(send!(objc_getClass(c"PDFDocument".as_ptr()), c"alloc", () -> Ref), c"initWithURL:", (Ref: u) -> Ref);
            pdf::release(u); (!d.is_null()).then(|| Doc(d, RefCell::default()))
        }
    }
    unsafe fn page(&self, n: usize) -> Option<(Ref, Turn, f32)> {
        unsafe {
            if n >= send!(self.0, c"pageCount", () -> usize) { return None; }
            let p = send!(self.0, c"pageAtIndex:", (usize: n) -> Ref);
            if p.is_null() { return None; }
            let r = send!(p, c"pageRef", () -> Ref);
            if r.is_null() { return None; }
            let size = pdf::size_of(r); Some((p, pdf::turn(r, size), size.1))
        }
    }
    fn sheet(&self, n: usize) -> Rc<Sheet> {
        if let Some(b) = self.1.borrow().get(&n) { return b.clone(); }
        // SAFETY: 只在这一条线上用；字和框都抄成自己的数据
        let mut l = unsafe { let pool = objc_autoreleasePoolPush(); let l = self.page(n).map_or(Sheet::default(), |(p, t, h)| {
            let s = send!(p, c"string", () -> Ref);
            let mut utf = vec![0u16; if s.is_null() { 0 } else { send!(s, c"length", () -> usize).min(100_000) }];
            if !utf.is_empty() { send!(s, c"getCharacters:range:", (*mut u16: utf.as_mut_ptr(), Span: Span { at: 0, len: utf.len() }) -> ()) }
            let most = utf.len().min(send!(p, c"numberOfCharacters", () -> usize));
            // characterBoundsAtIndex: 每过一个换行就错开一个字，所以逐字取选区的框
            // 行距特别密的，PDFKit 会把好多行并成一行，框高得离谱；这时上下改看墨迹的框
            let ink = |i: usize| send!(p, c"characterBoundsAtIndex:", (isize: i as isize) -> Rect);
            let mut tall: Vec<f64> = (0..most).step_by(3).map(|i| ink(i).h).collect(); tall.sort_by(f64::total_cmp);
            let tall = tall.get(tall.len() * 9 / 10).copied().unwrap_or(0.).max(1.);
            let mut skip = 0;
            let at = (0..most).filter_map(|i| {
                if utf[i] == 10 { skip += 1 }
                if utf[i] <= 32 { return None; }
                let one = send!(p, c"selectionForRange:", (Span: Span { at: i, len: 1 }) -> Ref);
                if one.is_null() { return None; }
                let mut r: Rect = send!(one, c"boundsForPage:", (Ref: p) -> Rect);
                if r.h > tall * 2.5 && r.w < r.h {
                    let k = ink(i - skip);
                    if k.w <= 0. || (k.x + k.w / 2. - r.x - r.w / 2.).abs() > tall { return None; }
                    r.y = k.y - if k.h < tall * 0.4 { tall * 0.3 } else { tall * 0.2 }; r.h = tall * 1.15;
                }
                if r.w <= 0. || r.h <= 0. { return None; }
                let ((a, b), (c, d)) = (t.to(r.x, r.y), t.to(r.x + r.w, r.y + r.h)); Some((i, [a.min(c), h - b.max(d), a.max(c), h - b.min(d)]))
            }).collect();
            Sheet { utf, at, side: false }
        }); objc_autoreleasePoolPop(pool); l };
        let down = l.at.windows(2).filter(|w| { let (a, b) = (w[0].1, w[1].1); (b[1] - a[1]).abs() > (b[0] - a[0]).abs() }).count();
        if down * 2 > l.at.len() { l.side = true; for b in &mut l.at { b.1 = swap(b.1) } }
        let l = Rc::new(l); self.1.borrow_mut().insert(n, l.clone()); l
    }
    /// 双击的那个词，由系统来分，中文也分得开
    fn word(&self, a: &Spot) -> Option<Range<usize>> {
        // SAFETY: 同上
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let r = self.page(a.0).and_then(|(p, t, h)| {
                let (x, y) = t.back(a.1, h - a.2);
                let s = send!(p, c"selectionForWordAtPoint:", (At: At { x, y }) -> Ref);
                if s.is_null() || send!(s, c"numberOfTextRangesOnPage:", (Ref: p) -> usize) == 0 { return None; }
                let r = send!(s, c"rangeAtIndex:onPage:", (usize: 0, Ref: p) -> Span); Some(r.at..r.at + r.len)
            });
            objc_autoreleasePoolPop(pool); r
        }
    }
    fn pick(&self, a: &Ask) -> Got {
        let none = Got { last: a.last, ..Default::default() };
        let s = self.sheet(a.from.0);
        if s.at.is_empty() { return Got { blank: true, ..none }; }
        let (from, to) = match a.clicks {
            1 => { let e = self.sheet(a.to.0); let (Some(i), Some(j)) = (s.caret(a.from.1, a.from.2), e.caret(a.to.1, a.to.2)) else { return none }; ((a.from.0, i.1), (a.to.0, j.1)) }
            2 => { let Some(r) = self.word(&a.from) else { return none }; ((a.from.0, r.start), (a.from.0, r.end)) }
            _ => { let Some((k, _)) = s.caret(a.from.1, a.from.2) else { return none }; let Some(r) = s.lines(0..s.utf.len()).into_iter().find(|r| r.0.contains(&k)) else { return none }; ((a.from.0, r.0.start), (a.from.0, r.0.end)) }
        };
        let (from, to) = if from <= to { (from, to) } else { (to, from) };
        let (mut text, mut marks) = (String::new(), vec![]);
        for n in from.0..=to.0 {
            let s = self.sheet(n); let all = s.utf.len();
            let r = if n == from.0 { from.1.min(all) } else { 0 }..if n == to.0 { to.1.min(all) } else { all };
            if r.start >= r.end { continue; }
            let (mut at, mut low) = (r.start, [0f32; 4]);
            for (l, mut b) in s.lines(r.clone()) {
                text += &String::from_utf16_lossy(&s.utf[at..l.start]); text.push('\n'); text += &String::from_utf16_lossy(&s.utf[l.clone()]); at = l.end;
                // 字框比行距高时上下会叠，叠着的地方颜色会变深
                let full = b; if b[1] < low[3] && b[3] > low[3] && b[0] < low[2] && b[2] > low[0] { b[1] = low[3] } low = full;
                let b = if s.side { swap(b) } else { b }; marks.push((n, [b[0], b[1], b[2] - b[0], b[3] - b[1]]));
            }
            text += &String::from_utf16_lossy(&s.utf[at..r.end]); text.push('\n');
        }
        Got { text: tidy(&text), marks, ..none }
    }
}
impl Sheet {
    /// 离这一点最近的是第几个字，光标该放在第几个字前面；上下比左右要紧，这样行尾的空白算这一行
    fn caret(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        let (x, y) = if self.side { (y, x) } else { (x, y) };
        let gap = |a: f32, b: f32, v: f32| (a - v).max(v - b).max(0.);
        let far = |b: &[f32; 4]| gap(b[1], b[3], y) * 20. + gap(b[0], b[2], x);
        let k = self.at.iter().enumerate().min_by(|a, b| far(&a.1.1).total_cmp(&far(&b.1.1)))?.0;
        let mid = |k: usize| { let b = self.at[k].1; (b[0] + b[2]) / 2. };
        // 倒着排的（转了 180 或 270 度）看旁边那个字在哪边
        let step = if k + 1 < self.at.len() { mid(k + 1) - mid(k) } else if k > 0 { mid(k) - mid(k - 1) } else { 1. };
        let near = |d: f32| d.abs() < (self.at[k].1[3] - self.at[k].1[1]) * 3.;
        let step = if !near(step) && k > 0 { mid(k) - mid(k - 1) } else { step };
        let i = self.at[k].0;
        let end = i + if (0xD800..0xDC00).contains(self.utf.get(i).unwrap_or(&0)) { 2 } else { 1 };
        Some((i, if (x > mid(k)) == (step >= 0. || !near(step)) { end } else { i }))
    }
    /// 把一段字按行分开，连同每行的框
    fn lines(&self, r: Range<usize>) -> Vec<(Range<usize>, [f32; 4])> {
        let mut l: Vec<(Range<usize>, [f32; 4])> = vec![];
        let mut last = [0f32; 4];
        for (i, b) in self.at.iter().filter(|x| r.contains(&x.0)) {
            let high = (b[3] - b[1]).max(last[3] - last[1]);
            if let Some((q, a)) = l.last_mut() && b[3].min(a[3]) - b[1].max(a[1]) > (b[3] - b[1]).min(a[3] - a[1]) * 0.5 && (b[0] - last[2]).max(last[0] - b[2]) < high * 3. {
                q.end = i + 1; *a = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
            } else { l.push((*i..i + 1, *b)) }
            last = *b;
        }
        for x in &mut l { while x.0.end < r.end && (0xDC00..0xE000).contains(&self.utf[x.0.end]) { x.0.end += 1 } }
        l
    }
}
pub fn work(path: PathBuf, todo: Receiver<Ask>, out: UnboundedSender<Got>) {
    let mut doc = None;
    while let Ok(mut a) = todo.recv() {
        while !a.last && let Ok(b) = todo.try_recv() { a = b } // 拖得快时只算最新的
        let d = doc.get_or_insert_with(|| Doc::open(&path));
        if out.unbounded_send(d.as_ref().map_or(Got { last: a.last, ..Default::default() }, |d| d.pick(&a))).is_err() { return; }
    }
}
/// 排版折开的行接回去：英文补空格、连字符去掉，中文直接连；明显比别的行短的，后面还是换行
fn tidy(s: &str) -> String {
    let s: String = s.chars().filter(|c| *c == '\n' || !c.is_control() && *c != '\u{fffc}').collect();
    let l: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let wide = |s: &str| crate::md::wide(s);
    let most = l.iter().map(|l| wide(l)).fold(0., f32::max);
    let mut out = String::new();
    for (i, x) in l.iter().enumerate() {
        if i > 0 {
            let (a, b) = (out.chars().next_back().unwrap_or(' '), x.chars().next().unwrap_or(' '));
            if wide(l[i - 1]) < most * 0.7 { out.push('\n') }
            else if a == '-' && b.is_ascii_lowercase() && out.chars().rev().nth(1).is_some_and(|c| c.is_ascii_alphabetic()) { out.pop(); }
            else if (a as u32) < 0x2E80 && (b as u32) < 0x2E80 { out.push(' ') }
        }
        out += x;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn joins_lines() {
        assert_eq!(tidy("We measure atten-\ntion from EEG while\npeople listen."), "We measure attention from EEG while people listen.");
        assert_eq!(tidy("注意力就是先比对，\n再按权重取内容，每"), "注意力就是先比对，再按权重取内容，每");
        assert_eq!(tidy("1 引言\n这一节讲为什么要用脑电来看注意力"), "1 引言\n这一节讲为什么要用脑电来看注意力");
        assert_eq!(tidy("\n \u{7}\n"), "");
    }
    #[test]
    fn picks_words() {
        let d = std::env::temp_dir().join(format!("kimi-words-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
        let p = d.join("字.pdf"); std::fs::write(&p, crate::pdf::sample("BT /F1 10 Tf 10 150 Td (Hello brave world) Tj ET")).unwrap();
        let doc = Doc::open(&p).unwrap();
        // 正放的一页：字在离底 150，也就是离顶大约 47
        let g = doc.pick(&Ask { from: (0, 9., 47.), to: (0, 99., 47.), clicks: 1, last: true });
        assert_eq!((g.text.as_str(), g.marks.len(), g.marks[0].0, g.last), ("Hello brave world", 1, 0, true));
        let [x, y, w, h] = g.marks[0].1; assert!((5. ..15.).contains(&x) && y > 30. && y + h < 60. && w > 65., "{:?}", g.marks);
        assert_eq!(doc.pick(&Ask { from: (0, 45., 47.), to: (0, 45., 47.), clicks: 2, last: true }).text, "brave");
        // 从右往左拖、只拖中间几个字（Hello 之后的空格到 brave 的末尾）
        let g = doc.pick(&Ask { from: (0, 61., 47.), to: (0, 36., 47.), clicks: 1, last: true }); assert_eq!(g.text, "brave");
        let g = doc.pick(&Ask { from: (0, 36., 47.), to: (1, 153., 32.), clicks: 1, last: true }); assert_eq!((g.text.replace('\n', " ").as_str(), g.marks.len()), ("brave world Hello", 2));
        // 转了 90 度的一页：字竖着走，靠右
        let g = doc.pick(&Ask { from: (1, 153., 9.), to: (1, 153., 99.), clicks: 1, last: true });
        assert_eq!(g.text, "Hello brave world"); let [x, _, w, h] = g.marks[0].1; assert!(x > 135. && h > 65. && w < 30., "{:?}", g.marks);
        // 两栏：在左栏拖几行，不带上右栏的
        let ink: String = (0..8).map(|i| format!("BT /F1 5 Tf 5 {} Td (left line {i} ab) Tj ET BT /F1 5 Tf 55 {} Td (right side {i} cd) Tj ET ", 180 - i * 7, 180 - i * 7)).collect();
        std::fs::write(&p, crate::pdf::sample(&ink)).unwrap(); let two = Doc::open(&p).unwrap();
        let g = two.pick(&Ask { from: (0, 2., 32.), to: (0, 40., 46.), clicks: 1, last: true }); assert!(g.text.starts_with("left line 2") && g.text.ends_with("left line 4 ab"), "{}", g.text); assert!(!g.text.contains("right"), "{}", g.text);
        let g = two.pick(&Ask { from: (0, 70., 32.), to: (0, 70., 32.), clicks: 3, last: true }); assert_eq!((g.text.as_str(), g.marks.len()), ("right side 2 cd", 1));
        // 行距比字还密的一页，PDFKit 会并成一大块
        let ink: String = (0..12).map(|i| format!("BT /F1 9 Tf 5 {} Td (row {i} abcdef) Tj ET ", 180 - i * 7)).collect();
        std::fs::write(&p, crate::pdf::sample(&ink)).unwrap(); let tight = Doc::open(&p).unwrap();
        let g = tight.pick(&Ask { from: (0, 2., 31.), to: (0, 90., 45.), clicks: 1, last: true }); assert_eq!(g.text, "row 2 abcdef row 3 abcdef row 4 abcdef"); assert!(g.marks.iter().all(|m| m.1[3] < 20.), "{:?}", g.marks);
        assert!(doc.pick(&Ask { from: (9, 0., 0.), to: (0, 0., 0.), clicks: 1, last: true }).text.is_empty());
        std::fs::remove_dir_all(d).ok();
    }
    /// 系统自带的论文，两栏或带公式：每行的框不离谱，整页选下来字不丢
    #[test]
    fn real_papers() {
        for f in ["article", "rose94", "bash"] {
            let Some(d) = Doc::open(Path::new(&format!("/usr/share/doc/bash/{f}.pdf"))) else { continue };
            for n in 1..4 {
                let s = d.sheet(n); if s.at.is_empty() { continue; }
                let l = s.lines(0..s.utf.len()); assert!(l.len() > 5 && l.len() < 200, "{f} {n} {}", l.len()); assert!(l.iter().all(|x| x.1[3] - x.1[1] < 40.), "{f} {n}");
                let g = d.pick(&Ask { from: (n, 0., 0.), to: (n, 5000., 5000.), clicks: 1, last: true });
                let count = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).count(); let (a, b) = (count(&g.text), count(&String::from_utf16_lossy(&s.utf)));
                assert!(a * 10 >= b * 9, "{f} {n} {a} {b}");
            }
        }
    }
}
