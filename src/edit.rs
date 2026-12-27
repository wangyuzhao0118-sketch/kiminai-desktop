//! 输入框里的文字和光标，不碰界面，方便测试。系统按 UTF-16 数位置，这里按字节存，进出都要换算。
use std::ops::Range;

#[derive(Clone, Default)]
pub struct Edit { pub text: String, pub sel: Range<usize>, pub back: bool, pub marked: Option<Range<usize>>, undo: Vec<(String, Range<usize>)>, redo: Vec<(String, Range<usize>)> }

pub fn from16(s: &str, n: usize) -> usize {
    let mut k = 0;
    for (i, c) in s.char_indices() { if k >= n { return i; } k += c.len_utf16() }
    s.len()
}
pub fn to16(s: &str, i: usize) -> usize { s[..i].encode_utf16().count() }
/// 一个“看起来的字”可能由几个字符拼成（表情、带声调的字母），删除和移动要一起走
fn glue(c: char) -> bool { matches!(c as u32, 0x300..=0x36F | 0x200D | 0x20E3 | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F) }
fn kind(c: char) -> u8 { if c.is_whitespace() { 0 } else if c.is_ascii_alphanumeric() || c == '_' { 1 } else if c.is_alphanumeric() { 2 } else { 3 } }

impl Edit {
    pub fn range16(&self, r: &Range<usize>) -> Range<usize> { to16(&self.text, r.start)..to16(&self.text, r.end) }
    pub fn range8(&self, r: &Range<usize>) -> Range<usize> { let a = from16(&self.text, r.start); a..from16(&self.text, r.end).max(a) }
    pub fn head(&self) -> usize { if self.back { self.sel.start } else { self.sel.end } }
    pub fn go(&mut self, i: usize) { self.sel = i..i; self.back = false }
    pub fn pull(&mut self, i: usize) {
        let tail = if self.back { self.sel.end } else { self.sel.start };
        self.back = i < tail;
        self.sel = i.min(tail)..i.max(tail);
    }
    pub fn prev(&self, i: usize) -> usize {
        let mut it = self.text[..i].char_indices().rev().peekable();
        while let Some((k, c)) = it.next() {
            if !glue(c) && !it.peek().is_some_and(|(_, p)| *p as u32 == 0x200D) { return k; }
        }
        0
    }
    pub fn next(&self, i: usize) -> usize {
        let mut it = self.text[i..].char_indices().skip(1).peekable();
        let mut join = false;
        for (k, c) in &mut it { if !glue(c) && !join { return i + k; } join = c as u32 == 0x200D }
        self.text.len()
    }
    pub fn word_left(&self, i: usize) -> usize {
        let t = self.text[..i].trim_end();
        let Some(c) = t.chars().next_back() else { return 0 };
        t.trim_end_matches(|x| kind(x) == kind(c)).len()
    }
    pub fn word_right(&self, i: usize) -> usize {
        let t = self.text[i..].trim_start();
        let Some(c) = t.chars().next() else { return self.text.len() };
        self.text.len() - t.trim_start_matches(|x| kind(x) == kind(c)).len()
    }
    pub fn word_at(&self, i: usize) -> Range<usize> { word_in(&self.text, i) }
    fn save(&mut self) {
        if self.undo.last().is_none_or(|u| u.0 != self.text) { self.undo.push((self.text.clone(), self.sel.clone())); }
        if self.undo.len() > 300 { self.undo.remove(0); }
        self.redo.clear();
    }
    /// 系统、输入法、语音输入写进来的字；at 是系统指定要替换的地方
    pub fn put(&mut self, at: Option<Range<usize>>, s: &str) {
        if self.marked.is_none() { self.save() }
        let r = at.or_else(|| self.marked.clone()).unwrap_or_else(|| self.sel.clone());
        self.text.replace_range(r.clone(), s);
        self.marked = None;
        self.go(r.start + s.len());
    }
    /// 还没定下来的字（拼音、语音正在听）；pick 从新写进去的字开头数，按 UTF-16
    pub fn mark(&mut self, at: Option<Range<usize>>, s: &str, pick: Option<Range<usize>>) {
        if self.marked.is_none() { self.save() }
        let r = at.or_else(|| self.marked.clone()).unwrap_or_else(|| self.sel.clone());
        self.text.replace_range(r.clone(), s);
        self.marked = (!s.is_empty()).then(|| r.start..r.start + s.len());
        let p = pick.map_or(s.len()..s.len(), |p| { let a = from16(s, p.start); a..from16(s, p.end).max(a) });
        self.sel = r.start + p.start..r.start + p.end;
        self.back = false;
    }
    pub fn cut(&mut self, r: Range<usize>) { let r = if self.sel.is_empty() { r } else { self.sel.clone() }; if !r.is_empty() { self.put(Some(r), "") } }
    pub fn undo(&mut self) { self.swap(false) }
    pub fn redo(&mut self) { self.swap(true) }
    fn swap(&mut self, again: bool) {
        if self.marked.is_some() { return; }
        let now = (self.text.clone(), self.sel.clone());
        let (from, to) = if again { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some((t, s)) = from.pop() { to.push(now); self.text = t; self.sel = s; self.back = false }
    }
    pub fn take(&mut self) -> String { let t = std::mem::take(&mut self.text); *self = Edit::default(); t }
}
pub fn word_in(s: &str, i: usize) -> Range<usize> {
    let Some(c) = s[i..].chars().next().or_else(|| s[..i].chars().next_back()) else { return i..i };
    let a = s[..i].trim_end_matches(|x| kind(x) == kind(c) && x != '\n').len();
    a..s.len() - s[i..].trim_start_matches(|x| kind(x) == kind(c) && x != '\n').len()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_utf16() {
        let s = "a你🙂b";
        assert_eq!((from16(s, 2), from16(s, 4), from16(s, 99)), (4, 8, 9));
        assert_eq!((to16(s, 4), to16(s, 8)), (2, 4));
    }
    #[test]
    fn pinyin_then_word() {
        let mut e = Edit::default();
        e.put(None, "我想");
        e.mark(None, "n", Some(1..1));
        e.mark(None, "ni h", Some(4..4));
        assert_eq!((e.text.as_str(), e.marked.clone()), ("我想ni h", Some(6..10)));
        e.put(None, "你好");
        assert_eq!((e.text.as_str(), e.marked.clone(), e.sel.clone()), ("我想你好", None, 12..12));
        e.undo();
        assert_eq!(e.text, "我想");
        e.redo();
        assert_eq!(e.text, "我想你好");
    }
    #[test]
    fn dictation_rewrites_earlier_words() {
        let mut e = Edit::default();
        e.put(None, "今天天汽很好🙂");
        let r = e.range8(&(2..4)); // 语音回头把“天汽”改成“天气”
        e.put(Some(r), "天气");
        assert_eq!(e.text, "今天天气很好🙂");
        e.mark(None, "", None);
        assert_eq!(e.marked, None);
        let r = e.range8(&(50..60)); // 范围超出也不能崩
        e.put(Some(r), "。");
    }
    #[test]
    fn moves_and_selects() {
        let mut e = Edit::default();
        e.put(None, "ab 你好👨‍👩‍👧!");
        let end = e.text.len();
        let family = e.prev(e.prev(end));
        assert_eq!(&e.text[family..end - 1], "👨‍👩‍👧");
        assert_eq!(e.next(family), end - 1);
        assert_eq!(e.word_left(9), 3);
        e.go(3); e.pull(0);
        assert_eq!((e.sel.clone(), e.head()), (0..3, 0));
        e.pull(9);
        assert_eq!((e.sel.clone(), e.head()), (3..9, 9));
        assert_eq!(word_in("你好，world 吗", 10), 9..14);
    }
}
