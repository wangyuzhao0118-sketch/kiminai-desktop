//! 函数卡里的算式：只认加减乘除、乘方和几个常见函数，不运行别的东西。照手机 App 的 Formula.kt。
use crate::tex::{Look, Mx, group, op, var, word};
use std::{collections::HashMap, f64::consts::{E, PI}};

#[derive(Clone, Debug, PartialEq)]
pub enum Ex { Num(f64), Sym(String), Neg(Box<Ex>), Bin(char, Box<Ex>, Box<Ex>), Fun(&'static str, Box<Ex>) }
use Ex::*;
pub type Vals = HashMap<String, f64>;
const FNS: [(&str, fn(f64) -> f64); 16] = [("sin", f64::sin), ("cos", f64::cos), ("tan", f64::tan), ("asin", f64::asin), ("acos", f64::acos), ("atan", f64::atan), ("sinh", f64::sinh), ("cosh", f64::cosh), ("tanh", f64::tanh), ("exp", f64::exp), ("ln", f64::ln), ("log", f64::log10), ("log10", f64::log10), ("log2", f64::log2), ("sqrt", f64::sqrt), ("abs", f64::abs)];
fn letter(c: char) -> bool { c.is_ascii_alphabetic() || ('α'..='ω').contains(&c) || ('Α'..='Ω').contains(&c) }

#[derive(Clone, Debug, PartialEq)]
enum Tok { N(f64), S(String), F(&'static str), C(char) }
fn tokens(src: &str, names: &[String]) -> Option<Vec<Tok>> {
    let own_pi = names.iter().any(|n| n == "π");
    let s: String = src.trim_matches(['`', '$', ' ']).replace("**", "^").chars().map(|c| match c { '×' | '·' | '∙' | '⋅' => "*".into(), '÷' => "/".into(), '−' | '–' | '—' => "-".into(), '（' => "(".into(), '）' => ")".into(), '²' => "^2".into(), '³' => "^3".into(), '√' => "sqrt".into(), 'π' if !own_pi => "pi".into(), c => c.to_string() }).collect();
    if s.trim().is_empty() || s.chars().count() > 300 { return None; }
    let mut known: Vec<&str> = names.iter().map(String::as_str).chain(["pi", "e"]).collect();
    known.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let mut fns: Vec<&'static str> = FNS.iter().map(|f| f.0).filter(|f| !names.iter().any(|n| n == f)).collect();
    fns.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let (mut t, mut i) = (vec![], 0);
    while i < s.len() {
        let r = &s[i..];
        let c = r.chars().next()?;
        if c == ' ' { i += 1 }
        else if c.is_ascii_digit() || c == '.' {
            let a = r.bytes().take_while(u8::is_ascii_digit).count();
            let b = if r[a..].starts_with('.') { r[a + 1..].bytes().take_while(u8::is_ascii_digit).count() } else { 0 };
            let n = if b > 0 { a + 1 + b } else { a };
            if n == 0 || s[..i].chars().next_back().is_some_and(letter) && t.last() != Some(&Tok::F("sqrt")) { return None; } // x2 说不清是 x² 还是 2x
            t.push(Tok::N(r[..n].parse().ok()?)); i += n;
        }
        else if letter(c) {
            let f = fns.iter().copied().find(|f| r.starts_with(f) && (*f == "sqrt" || r[f.len()..].trim_start().starts_with('(')));
            let n = known.iter().copied().find(|n| r.starts_with(n));
            match (f, n) {
                (Some(f), n) if f.len() >= n.map_or(0, str::len) => { t.push(Tok::F(f)); i += f.len() }
                (_, Some(n)) => { t.push(Tok::S(n.into())); i += n.len() }
                _ => return None,
            }
        }
        else if "+-*/^()".contains(c) { t.push(Tok::C(c)); i += 1 } else { return None }
    }
    Some(t)
}
struct Parser { t: Vec<Tok>, k: usize, deep: usize }
impl Parser {
    fn is(&mut self, c: char) -> bool { let y = self.t.get(self.k) == Some(&Tok::C(c)); if y { self.k += 1 } y }
    fn sum(&mut self) -> Option<Ex> { let mut a = self.product()?; loop { let o = if self.is('+') { '+' } else if self.is('-') { '-' } else { return Some(a) }; a = Bin(o, a.into(), self.product()?.into()) } }
    fn product(&mut self) -> Option<Ex> {
        let mut a = self.signed()?;
        loop {
            a = if self.is('*') { Bin('*', a.into(), self.signed()?.into()) } else if self.is('/') { Bin('/', a.into(), self.signed()?.into()) }
                else if matches!(self.t.get(self.k), Some(Tok::S(_) | Tok::F(_) | Tok::C('('))) { Bin('*', a.into(), self.power()?.into()) } else { return Some(a) } // 2x、2(x+1) 省了乘号
        }
    }
    fn signed(&mut self) -> Option<Ex> { self.deep += 1; if self.deep > 60 { return None; } let r = if self.is('-') { self.signed().map(|a| Neg(a.into())) } else if self.is('+') { self.signed() } else { self.power() }; self.deep -= 1; r }
    fn power(&mut self) -> Option<Ex> { let a = self.atom()?; if self.is('^') { Some(Bin('^', a.into(), self.signed()?.into())) } else { Some(a) } }
    fn atom(&mut self) -> Option<Ex> {
        self.k += 1;
        match self.t.get(self.k - 1)?.clone() {
            Tok::N(n) => Some(Num(n)),
            Tok::S(s) => Some(Sym(s)),
            Tok::F(f) => { self.deep += 1; if self.deep > 60 { return None; } let r = if self.is('(') { self.inside() } else { self.atom() }; self.deep -= 1; Some(Fun(f, r?.into())) }
            Tok::C('(') => self.inside(),
            _ => None,
        }
    }
    fn inside(&mut self) -> Option<Ex> { let a = self.sum()?; self.is(')').then_some(a) }
}
/// names：可以出现的字母。写了别的字母或别的写法就返回 None
pub fn formula(src: &str, names: &[String]) -> Option<Ex> { let mut p = Parser { t: tokens(src, names)?, k: 0, deep: 0 }; let e = p.sum()?; (p.k == p.t.len()).then_some(e) }
impl Ex {
    pub fn at(&self, v: &Vals) -> f64 {
        match self {
            Num(n) => *n,
            Sym(s) => v.get(s).copied().unwrap_or(match s.as_str() { "pi" => PI, "e" => E, _ => f64::NAN }),
            Neg(a) => -a.at(v),
            Fun(f, a) => FNS.iter().find(|x| x.0 == *f).map_or(f64::NAN, |x| x.1(a.at(v))),
            Bin(o, a, b) => { let (x, y) = (a.at(v), b.at(v)); match o { '+' => x + y, '-' => x - y, '*' => x * y, '/' => x / y, _ => x.powf(y) } }
        }
    }
    fn uses(&self, n: &str) -> bool { match self { Num(_) => false, Sym(s) => s == n, Neg(a) | Fun(_, a) => a.uses(n), Bin(_, a, b) => a.uses(n) || b.uses(n) } }
    fn num(&self) -> Option<f64> { if let Num(n) = self { Some(*n) } else { None } }
}

// ---------- 把参数代进去，写成人看的样子 ----------
fn clean(x: f64) -> Option<f64> { let r = (x * 1e4).round() / 1e4; (x.abs() < 1e9 && (r - x).abs() < 1e-9).then_some(r) }
/// 前面带负号的，返回去掉负号的那一半
fn minus(e: &Ex) -> Option<Ex> { match e { Num(n) if *n < 0. => Some(Num(-n)), Neg(a) => Some((**a).clone()), Bin(o @ ('*' | '/'), a, b) => Some(tidy(*o, minus(a)?, (**b).clone())), _ => None } }
fn neg(e: Ex) -> Ex { minus(&e).unwrap_or_else(|| if let Num(n) = e { Num(-n + 0.) } else { Neg(e.into()) }) }
fn tidy(o: char, a: Ex, b: Ex) -> Ex {
    let (x, y) = (a.num(), b.num());
    if let (Some(x), Some(y)) = (x, y) && let Some(r) = clean(match o { '+' => x + y, '-' => x - y, '*' => x * y, '/' => x / y, _ => x.powf(y) }) { return Num(r); }
    let lead = |e: &Ex| if let Bin('*', p, q) = e && let Num(_) = **p { Some(((**p).clone(), (**q).clone())) } else { None };
    match o {
        '+' => if x == Some(0.) { b } else if y == Some(0.) { a } else if let Some(m) = minus(&b) { tidy('-', a, m) } else { Bin('+', a.into(), b.into()) },
        '-' => if y == Some(0.) { a } else if x == Some(0.) { neg(b) } else if let Some(m) = minus(&b) { tidy('+', a, m) } else { Bin('-', a.into(), b.into()) },
        '*' => if x == Some(0.) || y == Some(0.) { Num(0.) } else if x == Some(1.) { b } else if y == Some(1.) { a } else if x == Some(-1.) { neg(b) } else if y.is_some() { tidy('*', b, a) }
            else if let (Some(_), Some((p, q))) = (x, lead(&b)) { tidy('*', tidy('*', a, p), q) }
            else if let Some(m) = minus(&b) { neg(tidy('*', a, m)) }
            else if let Some((p, q)) = lead(&b) { tidy('*', p, tidy('*', a, q)) } else { Bin('*', a.into(), b.into()) },
        '/' => if x == Some(0.) && y != Some(0.) { Num(0.) } else if y == Some(1.) { a } else { Bin('/', a.into(), b.into()) },
        _ => if y == Some(1.) { a } else if y == Some(0.) { Num(1.) } else { Bin('^', a.into(), b.into()) },
    }
}
fn put(e: &Ex, v: &Vals) -> Ex { match e { Num(_) => e.clone(), Sym(s) => v.get(s).map_or_else(|| e.clone(), |n| Num(*n)), Neg(a) => neg(put(a, v)), Fun(f, a) => Fun(f, put(a, v).into()), Bin(o, a, b) => tidy(*o, put(a, v), put(b, v)) } }
fn rank(e: &Ex) -> u8 { match e { Num(n) => if *n < 0. { 1 } else { 4 }, Sym(_) | Fun(..) => 4, Neg(_) => 1, Bin('+' | '-', ..) => 0, Bin('*' | '/', ..) => 2, _ => 3 } }
fn wrap(e: &Ex, least: u8) -> String { if rank(e) < least { format!("({})", write(e)) } else { write(e) } }
fn one(e: &Ex) -> bool { match e { Sym(_) => write(e).chars().count() == 1, Bin('^', a, _) => one(a), _ => false } }
fn low(e: &Ex) -> u8 { if rank(e) == 1 { 1 } else { 2 } }
fn write(e: &Ex) -> String {
    match e {
        Num(n) => neat(*n, 4), Sym(s) => if s == "pi" { "π".into() } else { s.clone() }, Neg(a) => format!("−{}", wrap(a, 2)),
        Fun("sqrt", a) => if rank(a) == 4 { format!("√{}", write(a)) } else { format!("√({})", write(a)) },
        Fun(f, a) => format!("{f}({})", write(a)),
        Bin('+', a, b) => format!("{} + {}", wrap(a, 0), wrap(b, 1)), Bin('-', a, b) => format!("{} − {}", wrap(a, 0), wrap(b, 2)),
        Bin('*', a, b) => {
            let last = if let Bin('*', _, l) = &**a { l } else { a };
            let first = if let Bin('*', f, _) = &**b { f } else { b };
            let r = wrap(b, 2);
            let close = last.num().is_some() && !r.starts_with(|c: char| c.is_ascii_digit() || c == '−') && !matches!(**first, Bin('/', ..)) || matches!(**last, Sym(_)) && one(last) && one(first);
            format!("{}{}{r}", wrap(a, low(a)), if close { "" } else { "·" })
        }
        Bin('/', a, b) => format!("{}/{}", wrap(a, low(a)), wrap(b, 3)),
        Bin(_, a, b) => wrap(a, 4) + &match b.num() { Some(p) if p == p.floor() && p.abs() < 100. => neat(p, 0).chars().map(|c| if c == '−' { '⁻' } else { "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().nth(c as usize - 48).unwrap_or(c) }).collect::<String>(), _ => format!("^{}", wrap(b, 4)) },
    }
}
pub fn show(e: &Ex, v: &Vals) -> String { write(&put(e, v)) }
/// 最多留几位小数，后面的 0 不写；很大的数加逗号，太大太小的写成 10 的几次方
pub fn neat(x: f64, digits: usize) -> String {
    if !x.is_finite() { return "—".into(); }
    if x == 0. { return "0".into(); }
    let a = x.abs();
    if !(1e-3..1e9).contains(&a) { let p = (a.log10() + 1e-12).floor() as i32; return format!("{}×10^{}", neat(x / 10f64.powi(p), 2), p.to_string().replace('-', "−")); }
    let n = if a >= 10_000. { 0 } else if a < 0.1 { digits.max(4) } else { digits };
    let k = 10f64.powi(n as i32);
    let s = format!("{:.n$}", ((a * k).round() / k).abs());
    let mut s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if a >= 10_000. { let mut i = s.len(); while i > 3 { i -= 3; s.insert(i, ',') } }
    if s == "0" || x > 0. { s } else { format!("−{s}") }
}

// ---------- 算式 → 课本样子的公式 ----------
fn name(n: &str) -> Mx {
    if n == "pi" { return var("π"); }
    let cut = n.find('_').map(|i| (i, i + 1)).or_else(|| n.find(|c: char| c.is_ascii_digit()).map(|i| (i, i)));
    if let Some((i, j)) = cut && i > 0 && j < n.len() { return Mx::Script(name(&n[..i]).into(), None, Some(word(&n[j..]).into())); }
    if n.chars().count() == 1 { var(n) } else { word(n) }
}
fn number(v: f64) -> Mx {
    let t = neat(v, 4);
    let (body, p) = t.split_once("×10^").map_or((t.as_str(), None), |(a, b)| (a, Some(b)));
    let mut l = vec![];
    if body.starts_with('−') { l.push(op("−", 0)) }
    l.push(word(body.trim_start_matches('−')));
    if let Some(p) = p { l.push(op("×", 2)); l.push(Mx::Script(word("10").into(), Some(word(p).into()), None)) }
    group(l)
}
fn many(x: Vec<Mx>) -> Mx { Mx::Group(x.into_iter().flat_map(|m| if let Mx::Group(l) = m { l } else { vec![m] }).collect()) }
fn fence(a: &str, m: Mx, b: &str) -> Mx { Mx::Fence(a.into(), m.into(), b.into()) }
fn first(e: &Ex) -> &Ex { if let Bin('*' | '^', a, _) = e { first(a) } else { e } }
/// 开头是数字，前面要写乘号
fn digit(e: &Ex) -> bool { match e { Num(_) => true, Bin('*' | '^' | '/', a, _) => digit(a), _ => false } }
const SHAPED: [&str; 3] = ["sqrt", "exp", "abs"];
fn call(f: &str, a: &Ex, up: Option<Mx>) -> Mx {
    let (n, low) = match f { "log10" => ("log".into(), "10"), "log2" => ("log".into(), "2"), "asin" | "acos" | "atan" => (format!("arc{}", &f[1..]), ""), f => (f.to_string(), "") };
    let w = Mx::Word(n, Look::Plain);
    let head = if up.is_none() && low.is_empty() { w } else { Mx::Script(w.into(), up.map(Box::new), (!low.is_empty()).then(|| word(low).into())) };
    many(vec![head, fence("(", lay(a, true), ")")])
}
fn lay(e: &Ex, small: bool) -> Mx {
    let least = |x: &Ex, n: u8| if rank(x) < n { fence("(", lay(x, small), ")") } else { lay(x, small) };
    match e {
        Num(n) => number(*n), Sym(s) => name(s), Neg(a) => many(vec![op("−", 0), least(a, 2)]),
        Fun("sqrt", a) => Mx::Root(lay(a, small).into(), None),
        Fun("exp", a) => Mx::Script(var("e").into(), Some(lay(a, true).into()), None),
        Fun("abs", a) => fence("|", lay(a, small), "|"),
        Fun(f, a) => call(f, a, None),
        Bin('+', a, b) => many(vec![least(a, 0), op("+", 2), least(b, 1)]), Bin('-', a, b) => many(vec![least(a, 0), op("−", 2), least(b, 2)]),
        Bin('*', a, b) => {
            let (x, y) = (least(a, low(a)), least(b, 2));
            if digit(b) { many(vec![x, op("·", 2), y]) } else if matches!(first(b), Fun(f, _) if !SHAPED.contains(f)) { many(vec![x, word("\u{2009}"), y]) } else { many(vec![x, y]) }
        }
        Bin('/', a, b) => {
            let sums = |e: &Ex| matches!(e, Bin('+' | '-', ..));
            if small && !sums(a) && !sums(b) { many(vec![least(a, low(a)), op("/", 0), least(b, 3)]) }
            else if let Some(m) = minus(a) { many(vec![op("−", 0), Mx::Frac(lay(&m, true).into(), lay(b, true).into(), true)]) }
            else { Mx::Frac(lay(a, true).into(), lay(b, true).into(), true) }
        }
        Bin(_, a, b) => {
            let up = lay(b, true);
            if let Fun(f, x) = &**a && !SHAPED.contains(f) && b.num().is_some_and(|n| n > 0.) { return call(f, x, Some(up)); }
            let base = if rank(a) < 4 || matches!(**a, Fun("exp" | "sqrt", _)) { fence("(", lay(a, small), ")") } else { lay(a, small) };
            Mx::Script(base.into(), Some(up.into()), None)
        }
    }
}
/// “y = …”，参数已经代进去
pub fn typeset(l: &Line, v: &Vals) -> Mx {
    let c: Vec<char> = l.name.chars().collect();
    let left = if c.first().is_some_and(|c| letter(*c)) && (c.len() == 1 || c.last().is_some_and(char::is_ascii_digit) && (c.len() == 2 || c.len() == 3 && c[1] == '_')) { name(&l.name) } else { word(&*l.name) };
    many(vec![left, op("=", 3), lay(&put(&l.e, v), false)])
}

// ---------- 函数卡 ----------
/// 能拖的一个量
#[derive(Clone, Debug, PartialEq)]
pub struct Knob { pub name: String, pub label: String, pub lo: f64, pub hi: f64, pub start: f64, pub unit: String }
fn nice(r: f64) -> Option<f64> { let p = 10f64.powf(r.log10().floor()); if p == 0. || !r.is_finite() { return None; } [1., 2., 5., 10.].into_iter().find(|s| s * p >= r * 0.999).map(|s| s * p) }
impl Knob {
    pub fn step(&self) -> f64 { let s = nice((self.hi - self.lo) / 120.).filter(|s| *s > 0.).unwrap_or(self.hi - self.lo); if self.hi - self.lo >= 20. && [self.lo, self.hi, self.start].iter().all(|x| *x == x.floor()) { s.max(1.) } else { s } }
    pub fn snap(&self, v: f64) -> f64 { let s = self.step(); if v <= self.lo + s * 0.3 { self.lo } else if v >= self.hi - s * 0.3 { self.hi } else { let x = (v / s).round() * s; (if s >= 1e-9 && x.abs() < 9e9 { (x * 1e9).round() / 1e9 } else { x }).clamp(self.lo, self.hi) } }
    pub fn say(&self, v: f64) -> String { format!("{}{}{}", neat(v, 2), if self.unit.starts_with(|c: char| c.is_ascii_alphabetic()) { " " } else { "" }, self.unit) }
}
#[derive(Clone, Debug)]
pub struct Line { pub name: String, pub e: Ex }
/// x：横着的那个量；knobs：能拖的；tall：她写明的上下范围
#[derive(Clone, Debug)]
pub struct Plot { pub lines: Vec<Line>, pub x: Knob, pub knobs: Vec<Knob>, pub tall: Option<(f64, f64)> }
fn value(s: &str) -> Option<f64> { formula(&s.replace([',', '，'], ""), &[])?.at(&Vals::new()).into_finite() }
trait Finite { fn into_finite(self) -> Option<f64>; }
impl Finite for f64 { fn into_finite(self) -> Option<f64> { self.is_finite().then_some(self) } }
fn range(s: &str) -> Option<(f64, f64)> {
    let mut s = s.to_string();
    for k in ["到", "至", "～", "…", ".."] { s = s.replace(k, "~") }
    let p: Vec<&str> = s.split('~').map(|x| x.trim().trim_matches('.')).filter(|x| !x.is_empty()).collect();
    let [a, b] = p[..] else { return None };
    let (a, b) = (value(a)?, value(b)?);
    (a < b && (b - a).is_finite()).then_some((a, b))
}
/// 前面一两行是式子；后面第一行是横着的量和范围，再后面是能拖的量：名字 说明 | 从 到 | 现在 | 单位
pub fn plot_of(src: &str) -> Option<Plot> {
    let (mut eq, mut rows, mut tall): (Vec<(String, String)>, Vec<Knob>, _) = (vec![], vec![], None);
    for l in src.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !l.contains(['|', '｜']) {
            let (a, b) = l.split_once('=')?;
            if !rows.is_empty() || a.is_empty() || b.contains('=') { return None; }
            eq.push((a.trim_matches([' ', '`', '$']).into(), b.into()));
            continue;
        }
        let c: Vec<&str> = l.trim_matches(['|', '｜']).split(['|', '｜']).map(|x| x.trim().trim_matches('`')).collect();
        let r = range(c.get(1)?)?;
        if c[0] == "纵轴" { tall = Some(r); continue; }
        let n = c[0].find(|x: char| !(letter(x) || x.is_ascii_digit() || x == '_')).unwrap_or(c[0].len());
        let (name, label) = c[0].split_at(n);
        if !name.starts_with(letter) || name.chars().count() > 8 { return None; }
        let at = c.get(2).copied().unwrap_or("");
        let start = if at.is_empty() { r.0 + (r.1 - r.0) / 2. } else { value(at)? };
        rows.push(Knob { name: name.into(), label: label.trim_matches([' ', '（', '）', '(', ')']).into(), lo: r.0, hi: r.1, start: start.clamp(r.0, r.1), unit: c.get(3).copied().unwrap_or("").into() });
    }
    let names: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
    if !(1..=2).contains(&eq.len()) || rows.is_empty() || (1..names.len()).any(|i| names[..i].contains(&names[i])) { return None; }
    let lines: Vec<Line> = eq.into_iter().map(|(n, f)| { let short = n.split('(').next().unwrap_or("").to_string(); Some(Line { name: if short.is_empty() { n } else { short }, e: formula(&f, &names)? }) }).collect::<Option<_>>()?;
    let x = rows.remove(0);
    rows.retain(|k| lines.iter().any(|l| l.e.uses(&k.name)));
    (rows.len() <= 6 && lines.iter().all(|l| l.name.chars().count() <= 20)).then_some(Plot { lines, x, knobs: rows, tall })
}
pub const DOTS: usize = 480;
pub fn curve(e: &Ex, x: &Knob, v: &Vals) -> Vec<f64> { let mut m = v.clone(); (0..=DOTS).map(|i| { m.insert(x.name.clone(), x.lo + (x.hi - x.lo) * i as f64 / DOTS as f64); e.at(&m) }).collect() }
fn finite(l: &[Vec<f64>]) -> Vec<f64> { let mut s: Vec<f64> = l.iter().flatten().copied().filter(|x| x.is_finite()).collect(); s.sort_by(f64::total_cmp); s }
/// 没写上下范围时自己定：盖住曲线，个别冲得太高的不管
pub fn fit(l: &[Vec<f64>]) -> (f64, f64) {
    let s = finite(l);
    if s.is_empty() { return (-1., 1.); }
    let (mut a, mut b, p, q) = (s[0], s[s.len() - 1], s[s.len() / 20], s[s.len() - 1 - s.len() / 20]);
    if b - a > 8. * (q - p) && q > p { a = p - (q - p) * 0.3; b = q + (q - p) * 0.3 }
    if a > 0. && a < b * 0.5 { a = 0. } else if b < 0. && b > a * 0.5 { b = 0. }
    if b - a < 1e-9 * a.abs().max(1.) { let d = (a.abs() * 0.5).max(1.); return ((a - d).max(-f64::MAX), (b + d).min(f64::MAX)); }
    let d = (b - a) * 0.12;
    (if a == 0. { 0. } else { (a - d).max(-f64::MAX) }, if b == 0. { 0. } else { (b + d).min(f64::MAX) })
}
/// 拖完以后曲线大半跑出去了，或者扁得看不清，就该重新定上下范围
pub fn lost(l: &[Vec<f64>], r: (f64, f64), strict: bool) -> bool {
    let s = finite(l);
    if s.is_empty() { return false; }
    let (h, tall) = (r.1 - r.0, s[s.len() - 1] - s[0]);
    let inside = s.iter().filter(|x| (r.0 - h * 0.02..=r.1 + h * 0.02).contains(x)).count() as f64;
    inside < s.len() as f64 * if strict { 0.12 } else { 0.6 } || !strict && tall > 0. && tall < h * 0.12
}
type Dot = (f64, f64);
/// 一条曲线上值得说的点：零点、最低、最高
fn marks(lo: f64, hi: f64, f: impl Fn(f64) -> f64) -> (Vec<f64>, Vec<Dot>, Vec<Dot>) {
    let gap = (hi - lo) / DOTS as f64;
    let x: Vec<f64> = (0..=DOTS).map(|i| lo + gap * i as f64).collect();
    let y: Vec<f64> = x.iter().map(|x| f(*x)).collect();
    let big = y.iter().filter(|y| y.is_finite()).fold(0f64, |a, y| a.max(y.abs()));
    let eps = big * 1e-9;
    let (mut z, mut lows, mut highs): (Vec<f64>, Vec<Dot>, Vec<Dot>) = (vec![], vec![], vec![]);
    if big == 0. { return (z, lows, highs); }
    let zero = |z: &mut Vec<f64>, v: f64| if z.iter().all(|a| (a - v).abs() >= gap * 1.01) { z.push(v) };
    for i in 1..DOTS {
        for s in [1., -1.] {
            let (a, b, c) = (y[i - 1] * s, y[i] * s, y[i + 1] * s);
            if !(b > a + eps && b >= c || b >= a && b > c + eps) || !a.is_finite() || !c.is_finite() { continue; }
            let (mut l, mut r) = (x[i - 1], x[i + 1]);
            for _ in 0..80 { let (p, q) = (l + (r - l) / 3., r - (r - l) / 3.); if f(p) * s < f(q) * s { l = p } else { r = q } }
            let u = (hi - lo) * 1e-7;
            let m = ((l + r) / 2. / u).round() * u;
            let v = f(m); let v = if v.abs() <= eps { 0. } else { v };
            if !v.is_finite() || (v - y[i]).abs() > (b - a).max(b - c) { continue; } // 冲到无穷远的不算最高点
            let o = if s > 0. { &mut highs } else { &mut lows };
            if o.iter().all(|d| (d.0 - m).abs() >= gap * 1.01) { o.push((m, v)); if v.abs() <= eps { zero(&mut z, m) } }
        }
    }
    for i in 0..=DOTS {
        if y[i].abs() <= eps { zero(&mut z, x[i]); continue; }
        if i == DOTS || !(y[i] * y[i + 1] < 0.) || y[i + 1].abs() <= eps { continue; }
        let (mut l, mut r) = (x[i], x[i + 1]);
        for _ in 0..60 { let m = (l + r) / 2.; if f(m) * y[i] > 0. { l = m } else { r = m } }
        let m = (l + r) / 2.;
        if f(m).abs() <= y[i].abs().max(y[i + 1].abs()) { zero(&mut z, m) }
    }
    if z.len() > DOTS / 8 { z.clear() }
    z.sort_by(f64::total_cmp);
    (z, lows, highs)
}
/// 算出来差一点点到 0 的，就是 0
pub fn still(y: f64, big: f64) -> f64 { if y.abs() < big * 1e-9 { 0. } else { y } }
pub fn peak(l: &[Vec<f64>]) -> f64 { finite(l).iter().fold(0., |a, y| f64::max(a, y.abs())) }
/// 图下面的一两句话，和要点出来的点
pub fn tell(p: &Plot, v: &Vals) -> (Vec<String>, Vec<Dot>) {
    let x = &p.x;
    let at = |e: &Ex, t: f64| { let mut m = v.clone(); m.insert(x.name.clone(), t); e.at(&m) };
    let big = peak(&p.lines.iter().map(|l| curve(&l.e, x, v)).collect::<Vec<_>>());
    let say = |y: f64| neat(still(y, big), 2);
    let xy = |q: &Dot| format!("（{}，{}）", neat(q.0, 2), say(q.1));
    let gap = |s: String| if s.ends_with(|c: char| c.is_ascii_digit()) { s + " " } else { s };
    let a = &p.lines[0];
    if let Some(b) = p.lines.get(1) {
        let z: Vec<Dot> = marks(x.lo, x.hi, |t| at(&a.e, t) - at(&b.e, t)).0.into_iter().map(|t| (t, at(&a.e, t))).collect();
        let s = if z.is_empty() { "两条线在图里没有碰到".into() } else if z.len() > 3 { format!("两条线有 {} 个交点", z.len()) } else { format!("两条线交于{}", z.iter().map(xy).collect::<Vec<_>>().join("、")) };
        let e = format!("{} = {}时，{}", x.name, gap(x.say(x.hi)), p.lines.iter().map(|l| format!("{} {}", l.name, say(at(&l.e, x.hi)))).collect::<Vec<_>>().join("，"));
        return (vec![s, e], if z.len() > 3 { vec![] } else { z });
    }
    let (z, lows, highs) = marks(x.lo, x.hi, |t| at(&a.e, t));
    let (mut out, mut dots, n) = (vec![], vec![], lows.len() + highs.len());
    if (1..=2).contains(&n) {
        out.push(highs.iter().map(|d| format!("最高点{}", xy(d))).chain(lows.iter().map(|d| format!("最低点{}", xy(d)))).collect::<Vec<_>>().join("，"));
        dots.extend(lows); dots.extend(highs);
    } else if n > 2 {
        let all = highs.iter().chain(&lows).map(|d| d.1);
        out.push(format!("来回了好几次，最高 {}，最低 {}", neat(all.clone().fold(f64::MIN, f64::max), 2), neat(all.fold(f64::MAX, f64::min), 2)));
    } else {
        let (s, t) = (at(&a.e, x.lo), at(&a.e, x.hi));
        if s.is_finite() && t.is_finite() { out.push(if (s - t).abs() < 1e-9 * s.abs().max(1.) { format!("{} 一直是 {}", a.name, say(s)) } else { format!("{} 从 {}到 {}，{} 从 {} 到 {}", x.name, gap(x.say(x.lo)), x.say(x.hi), a.name, say(s), say(t)) }) }
    }
    if z.len() > 3 { out.push(format!("和横轴有 {} 个交点", z.len())) }
    else if !z.is_empty() { out.push(format!("和横轴交于 {} = {}", x.name, z.iter().map(|t| neat(*t, 2)).collect::<Vec<_>>().join("、"))); dots.extend(z.iter().map(|t| (*t, 0.))) }
    else if n > 0 { out.push("在图里和横轴没有交点".into()) }
    (out, dots)
}
/// 坐标轴上写哪几个数
pub fn ticks(lo: f64, hi: f64, n: f64) -> Vec<f64> {
    let Some(s) = nice((hi - lo) / n) else { return vec![] };
    let a = (lo / s - 1e-9).ceil();
    (0..100).map(|k| (a + k as f64) * s).take_while(|x| x.is_finite() && *x <= hi + s * 1e-6).map(|x| if x.abs() < s * 1e-6 { 0. } else { x }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn vals(l: &[(&str, f64)]) -> Vals { l.iter().map(|(a, b)| (a.to_string(), *b)).collect() }
    fn f(s: &str) -> Option<Ex> { formula(s, &["a", "b", "c", "x", "x1"].map(String::from)) }
    #[test]
    fn calculates() {
        let v = vals(&[("x", 3.), ("a", 2.), ("x1", 7.)]);
        for (s, r) in [("2x+1", 7.), ("-x^2", -9.), ("2^3^2", 512.), ("a(x+1)", 8.), ("√(x+1)", 2.), ("x²", 9.), ("6/2/3", 1.), ("2^-1", 0.5), ("x1", 7.), ("sin(pi/2)", 1.), ("−x×2", -6.), ("log2(8)", 3.), ("3 - -2", 5.)] { assert!((f(s).unwrap().at(&v) - r).abs() < 1e-9, "{s}"); }
        for s in ["", "x2", "y", "2 +", "(x", "x)", "sin", "import os", "x;x", "1..2", "x == 2", &"(".repeat(200), &"-".repeat(299)] { assert!(f(s).is_none(), "{s}"); }
    }
    #[test]
    fn writes_nicely() {
        let s = |t: &str, v: &[(&str, f64)]| show(&f(t).unwrap(), &vals(v));
        assert_eq!(s("a*x^2 + b*x + c", &[("a", 1.), ("b", -2.), ("c", -3.)]), "x² − 2x − 3");
        assert_eq!(s("a*x^2 + b*x + c", &[("a", 0.), ("b", 0.), ("c", 0.)]), "0");
        assert_eq!(s("a*(1 + b/100)^x", &[("a", 60000.), ("b", 3.)]), "60,000·1.03^x");
        assert_eq!(s("a/(x+1)", &[("a", 2.)]), "2/(x + 1)");
        assert_eq!((neat(1234567.8, 2), neat(-0.5, 2), neat(0.012345, 2), neat(3e-7, 2), neat(2.0, 2)), ("1,234,568".into(), "−0.5".into(), "0.0123".into(), "3×10^−7".into(), "2".into()));
    }
    #[test]
    fn reads_plot() {
        let p = plot_of("y = a*x^2 + b*x + c\nx | -6 到 6\n纵轴 | -8 到 8\na 开口 | -3 到 3 | 1\nb | -6 ~ 6 | -2\nc | -6 至 6 | -3 | 米").unwrap();
        assert_eq!((p.knobs.len(), p.tall, p.knobs[0].label.as_str(), p.knobs[2].say(2.)), (3, Some((-8., 8.)), "开口", "2米".into()));
        let v = vals(&[("a", 1.), ("b", -2.), ("c", -3.)]);
        let (w, d) = tell(&p, &v);
        assert_eq!(w, ["最低点（1，−4）", "和横轴交于 x = −1、3"]);
        assert_eq!(d.len(), 3);
        for bad in ["y = x", "x | 1 到 2", "y = z\nx | 0 到 1", "y = x\nx | 2 到 1", "y = x = 2\nx | 0 到 1", "y = x\nx | 0 到 1\nx | 0 到 2"] { assert!(plot_of(bad).is_none(), "{bad}"); }
    }
    #[test]
    fn axes() { assert_eq!(ticks(-6., 6., 7.), [-6., -4., -2., 0., 2., 4., 6.]); assert_eq!(fit(&[vec![1., 5.]]), (0., 5.6)); assert_eq!(p100().snap(33.4), 33.); assert!(lost(&[vec![100.; 9]], (0., 1.), false)); }
    fn p100() -> Knob { Knob { name: "a".into(), label: String::new(), lo: 0., hi: 100., start: 50., unit: String::new() } }
}
