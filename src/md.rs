//! 读她写的回答：Markdown、行内样式和十种卡片。规则照手机 App 的 Logic.kt、Doc.kt。
use crate::{day::moment, plot, tex};
use std::{collections::HashSet, ops::Range};

/// kind：p、h、li、quote、code、math、table、hr，或者卡片的名字。mark 是列表前面的符号
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block { pub kind: &'static str, pub mark: String, pub text: String, pub level: usize, pub rows: Vec<Vec<String>> }
impl Block { fn new(kind: &'static str, text: impl Into<String>) -> Self { Block { kind, text: text.into(), ..Default::default() } } }
pub const CARDS: [&str; 12] = ["选项", "清单", "图表", "资料卡", "函数", "草稿", "时间", "日程", "多选", "流程", "分支", "学习"];

// ---------- 行内 ----------
/// 从 i 开始是一条完整的公式吗：内容、结尾
pub fn math_at(s: &str, i: usize) -> Option<(Range<usize>, usize)> {
    let b = s.as_bytes();
    let prev = if i > 0 { b[i - 1] } else { b' ' };
    let paren = b[i..].starts_with(b"\\(");
    if !paren && b[i] != b'$' || prev == b'\\' || !paren && prev == b'$' { return None; }
    let two = !paren && b.get(i + 1) == Some(&b'$');
    let start = i + if paren || two { 2 } else { 1 };
    let first = *b.get(start)?;
    if !paren && (first == b'$' || !two && first.is_ascii_whitespace()) { return None; }
    let mut k = start;
    while k < b.len() && k - start <= 6000 {
        match b[k] {
            b'\n' | b'\r' | b'`' => return None,
            b'\\' => {
                let n = s[k + 1..].chars().next()?;
                if paren && n == ')' { return (k > start).then_some((start..k, k + 2)); }
                if paren && n == '(' || "\n\r`".contains(n) { return None; }
                k += 1 + n.len_utf8();
            }
            b'$' if two => return (b.get(k + 1) == Some(&b'$') && b.get(k + 2) != Some(&b'$')).then_some((start..k, k + 2)),
            b'$' if !paren => return (!b[k - 1].is_ascii_whitespace() && !b.get(k + 1).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'$')).then_some((start..k, k + 1)),
            _ => k += 1,
        }
    }
    None
}
fn code_at(s: &str, i: usize) -> Option<(Range<usize>, usize)> {
    let b = s.as_bytes();
    if b[i] != b'`' || i > 0 && b[i - 1] == b'`' { return None; }
    let start = i + b[i..].iter().take_while(|c| **c == b'`').count();
    let end = start + s[start..].find(['`', '\n', '\r'])?;
    if end == start || b[end] != b'`' { return None; }
    Some((start..end, end + b[end..].iter().take_while(|c| **c == b'`').count()))
}
fn literal_at(s: &str, i: usize) -> Option<usize> { code_at(s, i).or_else(|| math_at(s, i)).map(|x| x.1) }
/// 找下一处 pat，跳过公式和代码，不跨行
fn seek(s: &str, from: usize, pat: &str) -> Option<usize> {
    let mut i = from;
    while i < s.len() {
        if s[i..].starts_with('\n') { return None; }
        if let Some(e) = literal_at(s, i) { i = e; continue; }
        if s[i..].starts_with(pat) { return Some(i); }
        i += s[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face { pub bold: bool, pub italic: bool, pub code: bool, pub strike: bool, pub link: Option<String> }
#[derive(Clone, Debug, PartialEq)]
pub enum Piece { Text(String, Face), Math { raw: String, src: String } }
fn host(u: &str) -> &str { let r = u.split("://").nth(1).unwrap_or(u); let r = &r[..r.find(['/', '?', '#']).unwrap_or(r.len())]; r.rsplit('@').next().unwrap_or(r) }
pub fn inline(s: &str) -> Vec<Piece> { let mut out = vec![]; put(s, &Face::default(), &mut out, 0); out }
fn put(s: &str, f: &Face, out: &mut Vec<Piece>, deep: usize) {
    let (mut i, mut from) = (0, 0);
    let add = |out: &mut Vec<Piece>, t: &str, f: Face| if !t.is_empty() { if let Some(Piece::Text(p, g)) = out.last_mut() && *g == f { p.push_str(t) } else { out.push(Piece::Text(t.into(), f)) } };
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    macro_rules! took { ($end:expr) => {{ i = $end; from = i; continue; }} }
    while i < s.len() {
        let r = &s[i..];
        let c = r.chars().next().unwrap();
        macro_rules! flush { () => { add(out, &s[from..i], f.clone()) } }
        if deep < 6 { match c {
            '`' => if let Some((x, e)) = code_at(s, i) { flush!(); add(out, &s[x], Face { code: true, ..f.clone() }); took!(e) },
            '$' | '\\' => {
                if let Some((x, e)) = math_at(s, i) { flush!(); out.push(Piece::Math { raw: s[i..e].into(), src: s[x].into() }); took!(e) }
                if c == '\\' && let Some(n) = r[1..].chars().next() && "\\`*_{}[]()#+-.!|>~$".contains(n) { flush!(); from = i + 1; i += 1 + n.len_utf8(); continue }
            }
            '*' | '~' if r.starts_with("**") || r.starts_with("~~") => {
                let p = &r[..2];
                if let Some(e) = seek(s, i + 2, p).filter(|e| *e > i + 2) { flush!(); let g = if c == '*' { Face { bold: true, ..f.clone() } } else { Face { strike: true, ..f.clone() } }; put(&s[i + 2..e], &g, out, deep + 1); took!(e + 2) }
                i += 2; continue
            }
            '*' if !word(s[..i].chars().next_back()) && !r[1..].starts_with(|c: char| c.is_whitespace()) => {
                if let Some(e) = seek(s, i + 1, "*").filter(|e| *e > i + 1 && !s[..*e].ends_with(|c: char| c.is_whitespace()) && !word(s[e + 1..].chars().next()) && !s[e + 1..].starts_with('*')) { flush!(); put(&s[i + 1..e], &Face { italic: true, ..f.clone() }, out, deep + 1); took!(e + 1) }
            }
            '!' | '[' if c == '[' || r.starts_with("![") => {
                let a = i + if c == '!' { 2 } else { 1 };
                if let Some(m) = s[a..].find(['[', ']', '\n']).map(|k| a + k).filter(|m| s[*m..].starts_with("](")) && let Some(z) = s[m..].find([')', '\n']).map(|k| m + k).filter(|z| s[*z..].starts_with(')')) {
                    let (name, to) = (&s[a..m], s[m + 2..z].split_whitespace().next().unwrap_or(""));
                    if c == '!' { flush!(); add(out, &if name.is_empty() { "［图片］".into() } else { format!("［图片：{name}］") }, f.clone()); took!(z + 1) }
                    if !name.is_empty() && !to.is_empty() {
                        flush!();
                        if to.starts_with("http") { let h = host(to); let t = if name.contains(h) { name.to_string() } else { format!("{name}（{h}）") }; put(&t, &Face { link: Some(to.into()), ..f.clone() }, out, 9) } else { put(name, f, out, deep + 1) }
                        took!(z + 1)
                    }
                }
            }
            'h' | '<' => {
                let u = r.strip_prefix('<').unwrap_or(r);
                if u.starts_with("https://") || u.starts_with("http://") {
                    let n = u.find(|c: char| c.is_whitespace() || "，。；、）)>\"'|".contains(c)).unwrap_or(u.len());
                    if n > 8 { flush!(); add(out, &u[..n], Face { link: Some(u[..n].into()), ..f.clone() }); let e = i + (r.len() - u.len()) + n; took!(e + (r.starts_with('<') && s[e..].starts_with('>')) as usize) }
                }
            }
            _ => {}
        } }
        i += c.len_utf8();
    }
    add(out, &s[from..], f.clone());
}
/// 去掉加粗和代码的记号，公式留着
pub fn plain(s: &str) -> String {
    let (mut out, mut i, mut from) = (String::new(), 0, 0);
    let strip = |t: &str| t.replace("**", "").replace('`', "");
    while i < s.len() {
        if let Some((_, e)) = math_at(s, i) { out += &strip(&s[from..i]); out += &s[i..e]; i = e; from = e } else { i += s[i..].chars().next().unwrap().len_utf8() }
    }
    (out + &strip(&s[from..])).trim().into()
}
/// 一格大概多宽：汉字算 1，其他算 0.56
pub fn wide(s: &str) -> f32 { s.lines().map(|l| l.replace("**", "").chars().filter(|c| *c != '`').map(|c| if c as u32 > 0x2E7F { 1. } else { 0.56 }).sum::<f32>()).fold(0., f32::max) }
pub fn flat(s: &str) -> String { s.chars().filter(|c| !c.is_whitespace()).collect() }

// ---------- 一块一块 ----------
/// 竖线的位置和长度；公式、代码里的和 \| 不算分隔，\| 返回长度 2
fn pipes(s: &str) -> Vec<(usize, usize, bool)> {
    let (mut out, mut i) = (vec![], 0);
    while i < s.len() {
        if let Some(e) = literal_at(s, i) { i = e; continue; }
        let c = s[i..].chars().next().unwrap();
        if c == '\\' && s[i + 1..].starts_with(['|', '｜']) { let n = 1 + s[i + 1..].chars().next().unwrap().len_utf8(); out.push((i, n, true)); i += n; continue; }
        if c == '|' || c == '｜' { out.push((i, c.len_utf8(), false)) }
        i += c.len_utf8();
    }
    out
}
fn cells(l: &str) -> Vec<String> {
    let t = l.trim(); let t = t.strip_prefix('|').unwrap_or(t);
    let done = |s: &str| s.trim().replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n");
    let (mut out, mut cell, mut at) = (vec![], String::new(), 0);
    for (i, n, esc) in pipes(t).into_iter().filter(|(i, n, _)| t[*i..i + n].ends_with('|')) {
        cell += &t[at..i]; at = i + n;
        if esc { cell.push('|') } else { out.push(done(&cell)); cell.clear(); if at == t.len() { return out; } }
    }
    out.push(done(&(cell + &t[at..]))); out
}
fn halves(l: &str) -> (String, String) {
    let t = l.trim().trim_matches(['|', '｜']).trim();
    match pipes(t).into_iter().find(|p| !p.2) { Some((i, n, _)) => (t[..i].trim().into(), t[i + n..].trim().into()), None => (t.into(), String::new()) }
}
fn digits(s: &str) -> usize { s.bytes().take_while(u8::is_ascii_digit).count() }
/// 去掉列表的开头
fn lead(l: &str) -> &str {
    let n = digits(l);
    let r = if n > 0 { l[n..].strip_prefix(['.', '、', ')']) } else { l.strip_prefix(['-', '*', '+', '•']) };
    r.filter(|r| r.starts_with(char::is_whitespace)).map_or(l, str::trim_start)
}
fn tick(t: &str) -> Option<(bool, &str)> { let on = if t.starts_with("[ ] ") { false } else if t.starts_with("[x] ") || t.starts_with("[X] ") { true } else { return None }; Some((on, t[4..].trim_start())).filter(|x| !x.1.is_empty()) }
fn ruled(t: &str) -> bool { t.contains('-') && t.chars().all(|c| "|:- ".contains(c)) }
fn hr(t: &str) -> bool { let Some(c) = t.chars().next() else { return false }; "-*_".contains(c) && t.chars().all(|x| x == c || x == ' ') && t.chars().filter(|x| *x == c).count() >= 3 }
fn close(s: &str, end: &str) -> Option<usize> {
    let mut i = 0;
    while i < s.len() { if s[i..].starts_with(end) { return Some(i); } let c = s[i..].chars().next().unwrap(); i += c.len_utf8(); if c == '\\' { i += s[i..].chars().next().map_or(0, char::len_utf8) } }
    None
}
pub fn blocks(src: &str) -> Vec<Block> {
    let lines: Vec<&str> = src.trim_start_matches('\u{FEFF}').lines().collect();
    let mut out: Vec<Block> = vec![];
    let (mut para, mut code, mut fence, mut info) = (String::new(), String::new(), String::new(), String::new());
    let mut depth: Vec<usize> = vec![];
    let (mut near, mut skip) = (false, 0);
    let fenced = |info: &str, code: &str| card(info, code).unwrap_or_else(|| if ["latex", "math", "tex"].contains(&info.to_lowercase().as_str()) && tex::tex(code).is_some() { Block::new("math", code.trim()) } else { Block { mark: info.to_lowercase(), ..Block::new("code", code.trim_end()) } });
    let formula = |s: &str| if tex::tex(s).is_some() { Block::new("math", s.trim()) } else { Block::new("code", s.trim()) };
    fn flush(out: &mut Vec<Block>, para: &mut String) { if !para.trim().is_empty() { out.push(Block::new("p", para.trim())) } para.clear() }
    for (k, l) in lines.iter().enumerate() {
        let t = l.trim();
        if !fence.is_empty() { if t.starts_with(&fence) { out.push(fenced(&info, &code)); code.clear(); fence.clear() } else { code += l; code.push('\n') } continue; }
        if k < skip { continue; }
        let x = l.replace('\t', "    "); let indent = x.len() - x.trim_start().len();
        if t.starts_with("$$") || t.starts_with("\\[") {
            let e = if t.starts_with("$$") { "$$" } else { "\\]" };
            let rest = &t[2..];
            match close(rest, e) {
                Some(z) if z + 2 == rest.len() => { flush(&mut out, &mut para); near = false; out.push(formula(&rest[..z])); continue; }
                Some(_) => {}
                None => for j in k + 1..(k + 61).min(lines.len()) {
                    let n = lines[j].trim();
                    if n.starts_with("```") || n.starts_with("~~~") || n.starts_with("\\[") || n.starts_with("$$") && (e != "$$" || n != "$$") { break; }
                    if let Some(z) = close(n, e) {
                        if z + 2 == n.len() { flush(&mut out, &mut para); near = false; let mut s = vec![rest]; s.extend(&lines[k + 1..j]); s.push(&n[..z]); out.push(formula(&s.join("\n"))); skip = j + 1 }
                        break;
                    }
                }
            }
            if skip > k { continue; }
        }
        if t.starts_with("```") || t.starts_with("~~~") {
            flush(&mut out, &mut para); near = false;
            let c = t.chars().next().unwrap();
            fence = t.chars().take_while(|x| *x == c).collect(); info = t.trim_matches(['`', '~', ' ']).into(); continue;
        }
        let mut list = |out: &mut Vec<Block>, para: &mut String, mark: String, text: &str| {
            flush(out, para);
            while depth.last().is_some_and(|d| *d > indent) { depth.pop(); }
            if depth.last().is_none_or(|d| *d < indent) { depth.push(indent) }
            out.push(Block { kind: "li", mark, text: text.into(), level: (depth.len() - 1).min(4), ..Default::default() });
        };
        let sharp = t.bytes().take_while(|c| *c == b'#').count();
        let num = digits(t);
        let prev = |c: &str| k > 0 && lines[k - 1].trim().starts_with(c);
        if t.is_empty() { flush(&mut out, &mut para); near = false }
        else if (1..=6).contains(&sharp) && t[sharp..].starts_with(' ') && !t[sharp..].trim().is_empty() {
            flush(&mut out, &mut para); depth.clear(); near = false;
            let h = t[sharp..].trim(); let e = h.trim_end_matches('#');
            out.push(Block { level: sharp, ..Block::new("h", if e.ends_with(' ') { e.trim_end() } else { h }) });
        }
        else if hr(t) { flush(&mut out, &mut para); depth.clear(); near = false; out.push(Block::new("hr", "")) }
        else if t.starts_with(['-', '*', '+', '•']) && lead(t).len() < t.len() && !lead(t).is_empty() {
            let b = lead(t);
            match tick(b) { Some((on, b)) => list(&mut out, &mut para, if on { "☑" } else { "☐" }.into(), b), None => list(&mut out, &mut para, "•".into(), b) }
            near = true;
        }
        else if num > 0 && t[num..].starts_with(['.', '、', ')']) && let Some(b) = t[num..].strip_prefix(['.', '、', ')']).map(str::trim_start).filter(|b| !b.is_empty() && !(t[num..].starts_with('.') && b.starts_with(|c: char| c.is_ascii_digit()) && t[num + 1..].starts_with(|c: char| c.is_ascii_digit()))) {
            list(&mut out, &mut para, format!("{}.", &t[..num]), b); near = true;
        }
        else if t.starts_with('>') {
            flush(&mut out, &mut para); near = false;
            let q = t.trim_start_matches(['>', ' ']);
            match out.last_mut().filter(|b| b.kind == "quote" && prev(">")) { Some(b) => { b.text.push('\n'); b.text += q } None => out.push(Block::new("quote", q)) }
        }
        else if t.starts_with('|') {
            flush(&mut out, &mut para); near = false;
            if !ruled(t) { match out.last_mut().filter(|b| b.kind == "table" && prev("|")) { Some(b) => b.rows.push(cells(t)), None => out.push(Block { rows: vec![cells(t)], ..Block::new("table", "") }) } }
        }
        else if near && indent > 0 && !out.is_empty() { let b = out.last_mut().unwrap(); b.text.push('\n'); b.text += t }
        else { near = false; if indent == 0 { depth.clear() } if !para.is_empty() { para.push('\n') } para += t }
    }
    if !fence.is_empty() && !code.trim().is_empty() { out.push(fenced(&info, &code)) }
    flush(&mut out, &mut para);
    out
}

// ---------- 卡片 ----------
fn card_name(info: &str) -> Option<(&'static str, &str)> {
    let k = CARDS.into_iter().find(|k| info.starts_with(k))?;
    let r = &info[k.len()..];
    if !r.is_empty() && !r.starts_with(|c: char| c.is_whitespace() || c == ':' || c == '：') { return None; }
    Some((k, r.trim_start_matches(|c: char| c.is_whitespace() || c == ':' || c == '：')))
}
fn unique(r: &[Vec<String>], key: impl Fn(&Vec<String>) -> String) -> bool { let mut s = HashSet::new(); r.iter().all(|x| s.insert(key(x))) }
/// 找出唯一的一个数：（位置，去掉逗号的数）
fn number(v: &str) -> Option<(Range<usize>, f64)> {
    let (b, mut i, mut got) = (v.as_bytes(), 0, None);
    while i < b.len() {
        if !b[i].is_ascii_digit() { i += 1; continue; }
        if got.is_some() { return None; }
        let start = if v[..i].ends_with('-') { i - 1 } else if v[..i].ends_with('−') { i - 3 } else { i };
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == b',') { i += 1 }
        if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() { i += 1; while i < b.len() && b[i].is_ascii_digit() { i += 1 } }
        got = Some((start..i, v[start..i].replace(',', "").replace('−', "-").parse().ok()?));
    }
    got
}
/// 写得不对就返回 None，照普通代码块显示。每种卡片的 rows 和手机上一样
pub fn card(info: &str, src: &str) -> Option<Block> {
    let (kind, rest) = card_name(info)?;
    let mut title = plain(rest);
    let lines: Vec<&str> = src.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let rows: Vec<Vec<String>> = match kind {
        "学习" => {
            if !crate::study::valid(&title,src.trim_end()) { return None }
            vec![vec![src.trim_end().into()]]
        }
        "选项" => {
            let mut r: Vec<Vec<String>> = vec![];
            for l in &lines { let (a, b) = halves(lead(l)); let a = plain(&a); if !r.iter().any(|x| x[0] == a) { r.push(vec![a, plain(&b)]) } }
            if !(1..=8).contains(&r.len()) || r.iter().any(|x| x[0].is_empty() || x[0].chars().count() > 200) { return None; }
            r
        }
        "清单" | "多选" => {
            let r: Vec<Vec<String>> = lines.iter().map(|l| { let t = lead(l); let (on, t) = tick(t).unwrap_or((false, t)); let (a, b) = halves(t); vec![plain(&a), plain(&b), if on { "x" } else { "" }.into()] }).collect();
            let many = kind == "多选";
            if !(1..=if many { 20 } else { 40 }).contains(&r.len()) || many && !unique(&r, |x| flat(&x[0])) || r.iter().any(|x| x[0].is_empty()) { return None; }
            r
        }
        "图表" => {
            let (name, unit) = halves(&title);
            let mut p: Vec<(String, String)> = lines.iter().filter(|l| !ruled(l)).map(|l| halves(lead(l))).collect();
            if p.first().is_some_and(|x| !x.1.contains(|c: char| c.is_ascii_digit())) { p.remove(0); }
            let mut r = vec![];
            for (a, b) in &p {
                let v = plain(b); let v = v.trim_start_matches('约').trim();
                let (at, n) = number(v)?;
                r.push((plain(a), format!("{}{}", &v[..at.start], &v[at.end..]).trim().to_string(), v[at].to_string(), n));
            }
            if !(2..=31).contains(&r.len()) || r.iter().any(|x| x.0.is_empty() || x.1 != r[0].1 || !x.3.is_finite() || x.3 < 0.) || r.iter().all(|x| x.3 == 0.) { return None; }
            let u = if r[0].1.is_empty() { unit } else { r[0].1.clone() };
            let gap = if u.starts_with(|c: char| c.is_ascii_alphabetic()) { " " } else { "" };
            title = name;
            r.into_iter().map(|x| vec![x.0, format!("{}{gap}{u}", x.2), x.3.to_string()]).collect()
        }
        "函数" => { plot::plot_of(src)?; vec![vec![src.into()]] }
        "流程" => {
            let r: Vec<Vec<String>> = lines.iter().enumerate().map(|(i, l)| { let side = i > 0 && (l.starts_with("+ ") || l.starts_with('＋')); let (a, b) = halves(lead(l.trim_start_matches('＋'))); vec![plain(&a), plain(&b), if side { "+" } else { "" }.into()] }).collect();
            if !(2..=14).contains(&r.len()) || r.iter().any(|x| x[0].is_empty() || x[0].chars().count() > 60 || x[1].chars().count() > 400) || layers(&r).iter().any(|l| l.len() > 3) { return None; }
            r
        }
        "分支" => {
            let (mut r, mut ask): (Vec<Vec<String>>, String) = (vec![], String::new());
            for l in &lines {
                if l.starts_with(['-', '*', '•']) && !l.starts_with("**") && l.chars().count() > 1 {
                    let t = l.trim_start_matches(|c| "-*•".contains(c)).trim();
                    let mut p = halves(t);
                    if p.1.is_empty() && let Some((i, n)) = seek(t, 0, "->").map(|i| (i, 2)).or_else(|| seek(t, 0, "→").map(|i| (i, 3))) { p = (t[..i].into(), t[i + n..].into()) }
                    let (a, b) = (plain(&p.0), plain(&p.1));
                    if ask.is_empty() || a.is_empty() || b.is_empty() { return None; }
                    r.push(vec![ask.clone(), a, b]);
                } else {
                    if !ask.is_empty() && r.last().is_none_or(|x| x[0] != ask) { return None; }
                    ask = plain(lead(l).trim_matches(['|', '｜', ' ']));
                    if question(&ask).is_empty() || r.iter().any(|x| question(&x[0]) == question(&ask)) { return None; }
                }
            }
            if r.last().is_none_or(|x| x[0] != ask) || !sound(&r) { return None; }
            r
        }
        "日程" => {
            if !(1..=6).contains(&lines.len()) { return None; }
            let mut rows = Vec::new();
            for line in &lines {
                let (date, text) = halves(lead(line));
                let stamp = moment(&plain(&date))?;
                if stamp.len()!=16 || !(1..=300).contains(&text.chars().count()) { return None; }
                rows.push(vec![stamp,text]);
            }
            rows
        }
        "时间" => {
            let mut r: Vec<Vec<String>> = vec![];
            for l in &lines {
                let (a, b) = halves(lead(l));
                let x = match moment(&plain(&a)) { Some(t) => vec![t, plain(&b)], None => vec![moment(&plain(&b))?, plain(&a)] };
                if !r.iter().any(|y| y[0] == x[0]) { r.push(x) }
            }
            if !(1..=5).contains(&r.len()) || r.iter().any(|x| x[0].len() != r[0][0].len()) { return None; }
            r
        }
        "草稿" => {
            let field = |l: &str| ["收件人", "抄送", "主题"].into_iter().find_map(|k| { let r = l.trim().strip_prefix(k)?.trim_start(); r.strip_prefix(['|', '｜', ':', '：']).map(|v| (k, plain(v))) });
            let all: Vec<&str> = src.trim_matches('\n').lines().collect();
            let n = all.iter().take_while(|l| field(l).is_some()).count();
            let mut r: Vec<Vec<String>> = vec![];
            for (k, v) in all[..n].iter().filter_map(|l| field(l)) { if !r.iter().any(|x| x[0] == k) { r.push(vec![k.into(), v]) } }
            let body = all[n..].iter().skip_while(|l| l.trim().is_empty() || l.trim() == "---").copied().collect::<Vec<_>>().join("\n").trim_end().to_string();
            if body.trim().is_empty() || body.chars().count() > 6000 || r.iter().any(|x| x[1].chars().count() > 500) { return None; }
            r.push(vec![String::new(), body]);
            r
        }
        _ => {
            let mut r: Vec<Vec<String>> = vec![];
            for l in &lines {
                if l.starts_with('#') { r.push(vec![plain(l.trim_start_matches(['#', ' '])), String::new()]); continue; }
                let c = r.last_mut()?;
                if l.starts_with('>') { c[1] = plain(l.trim_start_matches(['>', ' '])); continue; }
                let t = lead(l); let (a, b) = halves(t);
                if !b.is_empty() { c.push(plain(&a)); c.push(b) }
                else if let Some(i) = t.find('：').filter(|i| (1..=8).contains(&t[..*i].chars().count())) { c.push(plain(&t[..i])); c.push(t[i + 3..].trim().into()) }
                else { c.push(String::new()); c.push(a) }
            }
            if !(1..=10).contains(&r.len()) || r.iter().any(|x| x[0].is_empty() || x.len() < 4) { return None; }
            r
        }
    };
    Some(Block { rows, ..Block::new(kind, title) })
}
/// 流程的一排排：带 + 的和上一步同一排
pub fn layers(rows: &[Vec<String>]) -> Vec<Vec<usize>> { let mut out: Vec<Vec<usize>> = vec![]; for (i, x) in rows.iter().enumerate() { if x[2] == "+" && !out.is_empty() { out.last_mut().unwrap().push(i) } else { out.push(vec![i]) } } out }
fn question(s: &str) -> String { flat(s).trim_end_matches(['?', '？', '。']).into() }
fn next<'a>(rows: &'a [Vec<String>], to: &str) -> Option<&'a str> { let q = question(to); rows.iter().find(|r| question(&r[0]) == q).map(|r| r[0].as_str()) }
/// 每个问题都走得到、都有 2 到 4 个回答、不会绕圈，才画
fn sound(rows: &[Vec<String>]) -> bool {
    let asks: HashSet<&str> = rows.iter().map(|r| r[0].as_str()).collect();
    if !(1..=9).contains(&asks.len()) || rows.iter().any(|r| r[1].chars().count() > 40 || r[2].chars().count() > 400) { return false; }
    for q in &asks { let l: Vec<Vec<String>> = rows.iter().filter(|r| r[0] == *q).cloned().collect(); if !(2..=4).contains(&l.len()) || !unique(&l, |x| x[1].clone()) { return false; } }
    fn go<'a>(rows: &'a [Vec<String>], q: &'a str, on: &mut Vec<&'a str>, seen: &mut HashSet<&'a str>) -> bool {
        if on.contains(&q) { return false; }
        if !seen.insert(q) { return true; }
        on.push(q);
        let ok = rows.iter().filter(|r| r[0] == q).all(|r| match next(rows, &r[2]) { None => !r[2].ends_with(['?', '？']), Some(n) => go(rows, n, on, seen) });
        on.pop();
        ok
    }
    let mut seen = HashSet::new();
    go(rows, &rows[0][0], &mut vec![], &mut seen) && seen.len() == asks.len()
}
pub struct Step { pub ask: String, pub to: Vec<(String, String)>, pub pick: Option<usize> }
/// 照选过的回答走一遍：经过的问题，和走到头的结论
pub fn walk(rows: &[Vec<String>], path: &[usize]) -> (Vec<Step>, Option<String>) {
    let (mut out, mut q, mut k) = (vec![], rows[0][0].clone(), 0);
    loop {
        let to: Vec<(String, String)> = rows.iter().filter(|r| r[0] == q).map(|r| (r[1].clone(), r[2].clone())).collect();
        let pick = path.get(k).copied().filter(|n| *n < to.len());
        k += 1;
        let go = pick.map(|n| to[n].1.clone());
        out.push(Step { ask: q.clone(), to, pick });
        let Some(go) = go else { return (out, None) };
        match next(rows, &go) { Some(n) => q = n.into(), None => return (out, Some(go)) }
    }
}
pub fn trail(title: &str, steps: &[Step], end: Option<&str>) -> String {
    let said: Vec<String> = steps.iter().filter_map(|s| s.pick.map(|n| format!("{}{}", s.ask, s.to[n].0))).collect();
    format!("{}：{}。{}\n", if title.is_empty() { "我照着分支走".into() } else { format!("我照着“{title}”走") }, said.join("，"), match end { None => format!("接下来问我“{}”，", steps.last().map_or("", |s| &s.ask)), Some(e) => format!("结论是：{}。", e.trim_end_matches('。')) })
}
/// 草稿发回给她的样子；第一句固定，她看到就按原文填
pub const SEND: &str = "按这份发，一个字都不要改：";
pub const PICKED: &str = "选了：";
pub const SETTLED: &str = "就定 ";
pub fn draft_text(rows: &[(String, String)]) -> String { rows.iter().map(|(n, v)| if n.is_empty() { format!("\n{}", v.trim()) } else { format!("{n}：{}", v.trim()) }).collect::<Vec<_>>().join("\n").trim().into() }

#[cfg(test)]
mod tests {
    use super::*;
    fn show(s: &str) -> String { inline(s).iter().map(|p| match p { Piece::Math { src, .. } => format!("<m {src}>"), Piece::Text(t, f) => format!("{}{}{}{}{}{t}", if f.bold { "B:" } else { "" }, if f.italic { "I:" } else { "" }, if f.code { "C:" } else { "" }, if f.strike { "S:" } else { "" }, if f.link.is_some() { "L:" } else { "" }) }).collect::<Vec<_>>().join("|") }
    #[test]
    fn reads_inline() {
        assert_eq!(show("写成 $x^2$，**很重要**。"), "写成 |<m x^2>|，|B:很重要|。");
        assert_eq!(show("一杯 $5，两杯 $10"), "一杯 $5，两杯 $10");
        assert_eq!(show("路径 $HOME/$USER 和 \\$5"), "路径 $HOME/$USER 和 $5");
        assert_eq!(show("**粗体里 $a*b*c$ 也对**"), "B:粗体里 |<m a*b*c>|B: 也对");
        assert_eq!(show("用 `a**b` 和 *斜的*，~~不要~~"), "用 |C:a**b| 和 |I:斜的|，|S:不要");
        assert_eq!(show("2 * 3 * 4 和 a*b*c"), "2 * 3 * 4 和 a*b*c");
        assert_eq!(show("看 [论文](https://arxiv.org/abs/1) 和 https://a.com/x，好"), "看 |L:论文（arxiv.org）| 和 |L:https://a.com/x|，好");
        assert_eq!(show("还没写完的 \\(x"), "还没写完的 (x");
        assert_eq!(show("\\(x+1\\) 和 $$y$$"), "<m x+1>| 和 |<m y>");
        for s in ["", "$", "$$", "$$$$", "\\", "\\(", "**", "****", "`", "``", "[", "[]()", "![](", "<http", "~~", "*", "$\\", "\\($", "好$好"] { inline(s); }
        inline(&"\\(".repeat(3000)); inline(&"**a".repeat(2000));
    }
    fn kinds(s: &str) -> String { blocks(s).iter().map(|b| b.kind).collect::<Vec<_>>().join(" ") }
    #[test]
    fn reads_blocks() {
        assert_eq!(kinds("# 标题\n\n一段\n接着\n\n- 甲\n  - 乙\n1. 丙\n\n> 引用\n> 两行\n\n---\n| a | b |\n|---|---|\n| $|x|$ | 2 |\n\n```py\nx\n```\n$$x^2$$"), "h p li li li quote hr table code math");
        let b = blocks("- 甲\n  - 乙\n    接着\n- [x] 丙\n2、丁");
        assert_eq!(b.iter().map(|b| format!("{}{}{}", b.level, b.mark, b.text)).collect::<Vec<_>>(), ["0•甲", "1•乙\n接着", "0☑丙", "02.丁"]);
        assert_eq!(blocks("| 绝对值 | $|x|$ |\n|--|--|\n| a\\|b | c |")[0].rows, vec![vec!["绝对值", "$|x|$"], vec!["a|b", "c"]]);
        assert_eq!(kinds("3.14 是圆周率"), "p");
        assert_eq!(kinds("````\n```选项\n这是例子 | 不是卡片\n```\n````"), "code");
        assert_eq!(kinds("$$\n\\frac{a}{b}\n$$\n后"), "math p");
        assert_eq!(kinds("$$ 没写完\n```text\n$$\n```"), "p code");
    }
    #[test]
    fn reads_cards() {
        let c = |i: &str, s: &str| card(i, s).map(|b| b.rows.iter().map(|r| r.join("|")).collect::<Vec<_>>().join(";"));
        assert_eq!(c("选项", "- 写报告 | 明天要交\n看论文"), Some("写报告|明天要交;看论文|".into()));
        assert_eq!(c("清单", "- [x] 甲 | 说明\n- [ ] 乙"), Some("甲|说明|x;乙||".into()));
        assert_eq!(c("图表 花费 | 元", "周一 | 12\n周二 | 约 1,300.5"), Some("周一|12元|12;周二|1,300.5元|1300.5".into()));
        assert_eq!(c("图表", "甲 | 1 元\n乙 | 2 次"), None);
        assert_eq!(c("资料卡", "# 甲\n年份 | 2025\n公式：$\\frac{a}{b}$\n一句话\n> 下载"), Some("甲|下载|年份|2025|公式|$\\frac{a}{b}$||一句话".into()));
        assert_eq!(c("日程 考前复习", "2027-01-05 19:30 | 练题\n2027-01-06 8:00 | 错题"), Some("2027-01-05 19:30|练题;2027-01-06 08:00|错题".into()));
        assert_eq!(c("日程", "08:00 | 练习"), None);
        assert_eq!(c("日程", "2027-02-30 17:30 | 不存在"), None);
        assert_eq!(c("时间 几点", "2026-12-27 8:00 | 早\n2026年12月28日（周一）14:30"), Some("2026-12-27 08:00|早;2026-12-28 14:30|".into()));
        assert_eq!(c("时间", "08:00\n2026-12-27 08:00"), None);
        assert_eq!(c("草稿 回信", "收件人 | 王老师\n主题：好\n\n您好：\n\n谢谢"), Some("收件人|王老师;主题|好;|您好：\n\n谢谢".into()));
        assert_eq!(c("流程", "甲 | 一\n+ 乙\n丙"), Some("甲|一|;乙||+;丙||".into()));
        assert_eq!(c("选项卡", "甲\n乙"), None);
        assert_eq!(c("函数", "y = a*x^2\nx | -6 到 6\na | -3 到 3 | 1"), Some("y = a*x^2\nx | -6 到 6\na | -3 到 3 | 1".into()));
    }
    #[test]
    fn walks_branches() {
        let s = "开着吗？\n- 开着 | 进得去吗？\n- 没开 -> 启动它\n**进得去吗？**\n- 能 | 好\n- 不能 | 看日志";
        let r = card("分支 连不上", s).unwrap().rows;
        let (st, end) = walk(&r, &[0, 1]);
        assert_eq!((st.len(), end.as_deref()), (2, Some("看日志")));
        assert_eq!(trail("连不上", &st, end.as_deref()), "我照着“连不上”走：开着吗？开着，进得去吗？不能。结论是：看日志。\n");
        assert_eq!(walk(&r, &[1]).1.as_deref(), Some("启动它"));
        for bad in ["甲？\n- 是 | **\n- 否 | 好", "甲？\n- 是 | 甲？\n- 否 | 完", "甲？\n- 是 | 乙？\n- 否 | 完", "甲？\n- 是 | 好"] { assert!(card("分支", bad).is_none(), "{bad}"); }
    }
}
