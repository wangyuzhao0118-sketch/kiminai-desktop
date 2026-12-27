//! 公式：把 LaTeX 读成一棵树，由 math.rs 排版。照手机 App 的 Tex.kt 翻过来，两边认法要一致。

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look { Italic, Plain, Bold }

#[derive(Clone, Debug, PartialEq)]
pub enum Mx {
    Word(String, Look),
    /// 留空：0 紧挨着，1 后面一点（逗号），2 两边一点（加减），3 两边多些（等号）
    Op(String, u8),
    Group(Vec<Mx>),
    Frac(Box<Mx>, Box<Mx>, bool),
    Root(Box<Mx>, Option<Box<Mx>>),
    Script(Box<Mx>, Option<Box<Mx>>, Option<Box<Mx>>),
    Fence(String, Box<Mx>, String),
    Mat(Vec<Vec<Mx>>, bool),
    Over(String, Box<Mx>),
    /// 求和、积分；true 时上下标写在正上正下
    Big(String, bool),
}
use Mx::*;

const GREEK: &str = "alpha α beta β gamma γ delta δ epsilon ϵ varepsilon ε zeta ζ eta η theta θ vartheta ϑ iota ι kappa κ lambda λ mu μ nu ν xi ξ pi π rho ρ sigma σ tau τ upsilon υ phi ϕ varphi φ chi χ psi ψ omega ω Gamma Γ Delta Δ Theta Θ Lambda Λ Xi Ξ Pi Π Sigma Σ Phi Φ Psi Ψ Omega Ω ell ℓ hbar ℏ partial ∂ nabla ∇ infty ∞ emptyset ∅ varnothing ∅ forall ∀ exists ∃ Re ℜ Im ℑ dots … ldots … cdots ⋯ vdots ⋮ ddots ⋱ prime ′ degree ° circ ∘ top ⊤ bot ⊥ angle ∠ triangle △ % % $ $ & & # # _ _ { { } } | ‖ Vert ‖ vert | langle ⟨ rangle ⟩ lfloor ⌊ rfloor ⌋ lceil ⌈ rceil ⌉ lbrace { rbrace }";
const BIN: &str = "cdot · times × div ÷ pm ± mp ∓ ast ∗ star ⋆ odot ⊙ oplus ⊕ otimes ⊗ cup ∪ cap ∩ setminus ∖ wedge ∧ land ∧ vee ∨ lor ∨ bullet •";
const REL: &str = "le ≤ leq ≤ leqslant ≤ ge ≥ geq ≥ geqslant ≥ ne ≠ neq ≠ approx ≈ equiv ≡ sim ∼ simeq ≃ cong ≅ propto ∝ ll ≪ gg ≫ in ∈ notin ∉ ni ∋ subset ⊂ subseteq ⊆ supset ⊃ supseteq ⊇ to → rightarrow → leftarrow ← gets ← leftrightarrow ↔ Rightarrow ⇒ implies ⇒ Leftarrow ⇐ Leftrightarrow ⇔ iff ⇔ mapsto ↦ longrightarrow ⟶ uparrow ↑ downarrow ↓ mid ∣ parallel ∥ perp ⊥ colon : coloneqq ≔ triangleq ≜ models ⊨ vdash ⊢";
const BIGS: &str = "sum ∑ prod ∏ int ∫ iint ∬ oint ∮ bigcup ⋃ bigcap ⋂ bigoplus ⨁";
const NAMES: &str = "sin cos tan cot sec csc arcsin arccos arctan sinh cosh tanh log ln lg exp max min sup inf lim arg argmax argmin det dim ker gcd Pr deg softmax";
const UNDER: [&str; 9] = ["lim", "max", "min", "sup", "inf", "argmax", "argmin", "arg max", "arg min"];
const BOARD: &str = "R ℝ N ℕ Z ℤ Q ℚ C ℂ P ℙ E 𝔼 1 𝟙";
const CURLY: &str = "L ℒ N 𝒩 O 𝒪 D 𝒟 F ℱ H ℋ B ℬ R ℛ E ℰ M ℳ X 𝒳 Y 𝒴";

fn find(table: &'static str, key: &str) -> Option<&'static str> {
    let mut it = table.split(' ');
    while let (Some(k), Some(v)) = (it.next(), it.next()) {
        if k == key { return Some(v); }
    }
    None
}
pub fn word(s: impl Into<String>) -> Mx { Word(s.into(), Look::Plain) }
pub fn var(s: impl Into<String>) -> Mx { Word(s.into(), Look::Italic) }
pub fn op(s: &str, gap: u8) -> Mx { Op(s.into(), gap) }
pub fn group(mut l: Vec<Mx>) -> Mx { if l.len() == 1 { l.remove(0) } else { Group(l) } }

type R<T> = Result<T, ()>;
type Stop<'a> = &'a dyn Fn(&Reader) -> bool;
struct Reader { s: Vec<char>, i: usize, deep: usize }

/// 读不懂就返回 None，照原文显示
pub fn tex(src: &str) -> Option<Mx> {
    let t = src.trim();
    if t.is_empty() || t.chars().count() > 2000 { return None; }
    let mut r = Reader { s: t.chars().collect(), i: 0, deep: 0 };
    let a = r.many(&|_| false).ok()?;
    (r.i >= r.s.len()).then_some(a)
}

impl Reader {
    fn at(&self) -> Option<char> { self.s.get(self.i).copied() }
    fn has(&self, t: &str) -> bool { t.chars().enumerate().all(|(k, c)| self.s.get(self.i + k) == Some(&c)) }
    fn blank(&mut self) { while self.at().is_some_and(char::is_whitespace) { self.i += 1 } }
    fn many(&mut self, stop: Stop) -> R<Mx> {
        self.deep += 1;
        if self.deep > 40 { return Err(()); }
        let mut l: Vec<Mx> = vec![];
        loop {
            self.blank();
            let Some(c) = self.at() else { break };
            if stop(self) { break; }
            if c == '^' || c == '_' {
                self.i += 1;
                let x = Some(Box::new(self.arg()?));
                let b = l.pop().unwrap_or(Group(vec![]));
                l.push(match b {
                    Script(b, None, down) if c == '^' => Script(b, x, down),
                    Script(b, up, None) if c == '_' => Script(b, up, x),
                    b if c == '^' => Script(Box::new(b), x, None),
                    b => Script(Box::new(b), None, x),
                });
                continue;
            }
            if c == '\'' {
                self.i += 1;
                let b = l.pop().unwrap_or(Group(vec![]));
                l.push(match b {
                    Script(b, Some(u), d) => Script(b, Some(Box::new(Group(vec![*u, word("′")]))), d),
                    Script(b, None, d) => Script(b, Some(Box::new(word("′"))), d),
                    b => Script(Box::new(b), Some(Box::new(word("′"))), None),
                });
                continue;
            }
            if c == '}' { return Err(()); }
            if let Some(x) = self.one()? { l.push(x) }
        }
        self.deep -= 1;
        Ok(group(l))
    }
    fn arg(&mut self) -> R<Mx> {
        self.blank();
        let c = self.at().ok_or(())?;
        if c.is_ascii_digit() { self.i += 1; return Ok(word(c)); }
        if "^_}&".contains(c) { return Err(()); }
        Ok(self.one()?.unwrap_or(Group(vec![])))
    }
    fn raw(&mut self) -> R<String> {
        self.blank();
        if !self.has("{") { let c = self.at().ok_or(())?; self.i += 1; return Ok(c.into()); }
        let (mut n, a) = (0, self.i);
        while let Some(c) = self.at() {
            self.i += 1;
            match c {
                '\\' => self.i += 1,
                '{' => n += 1,
                '}' => { n -= 1; if n == 0 { return Ok(self.s[a + 1..self.i - 1].iter().collect()); } }
                _ => {}
            }
        }
        Err(())
    }
    fn one(&mut self) -> R<Option<Mx>> {
        let c = self.at().ok_or(())?;
        if c == '\\' { return self.command(); }
        if c == '{' {
            self.i += 1;
            let a = self.many(&|r| r.has("}"))?;
            if self.at().is_none() { return Err(()); }
            self.i += 1;
            return Ok(Some(a));
        }
        if c.is_ascii_digit() {
            let a = self.i;
            while self.at().is_some_and(|d| d.is_ascii_digit() || ".,".contains(d) && self.s.get(self.i + 1).is_some_and(char::is_ascii_digit)) { self.i += 1 }
            return Ok(Some(word(self.s[a..self.i].iter().collect::<String>())));
        }
        if c as u32 > 0x2E7F {
            let a = self.i;
            while self.at().is_some_and(|d| d as u32 > 0x2E7F) { self.i += 1 }
            return Ok(Some(word(self.s[a..self.i].iter().collect::<String>())));
        }
        if c == '&' { return Err(()); }
        self.i += 1;
        Ok(Some(match c {
            _ if c.is_ascii_alphabetic() || ('α'..='ω').contains(&c) => var(c),
            '~' => word(" "),
            '/' => op("/", 0),
            '-' => op("−", 2),
            '*' => op("∗", 2),
            '+' => op("+", 2),
            _ if "=<>≤≥≠≈→∈:".contains(c) => op(&c.to_string(), 3),
            ',' | ';' => op(&c.to_string(), 1),
            _ => op(&c.to_string(), 0),
        }))
    }
    fn name(&mut self) -> R<String> {
        let c = self.at().ok_or(())?;
        let a = self.i;
        self.i += 1;
        if c.is_ascii_alphabetic() { while self.at().is_some_and(|c| c.is_ascii_alphabetic()) { self.i += 1 } }
        Ok(self.s[a..self.i].iter().collect())
    }
    fn delim(&mut self) -> R<String> {
        self.blank();
        let c = self.at().ok_or(())?;
        self.i += 1;
        if c != '\\' { return Ok(if c == '.' { String::new() } else { c.into() }); }
        let n = self.name()?;
        find(GREEK, &n).map(Into::into).ok_or(())
    }
    fn command(&mut self) -> R<Option<Mx>> {
        self.i += 1;
        let n = self.name()?;
        if let Some(g) = find(GREEK, &n) {
            let c = g.chars().next().unwrap();
            return Ok(Some(if ('α'..='ϵ').contains(&c) { var(g) } else if "%$&#_{}".contains(n.as_str()) { op(g, 0) } else { word(g) }));
        }
        if let Some(x) = find(BIN, &n) { return Ok(Some(op(x, 2))); }
        if let Some(x) = find(REL, &n) { return Ok(Some(op(x, 3))); }
        if let Some(x) = find(BIGS, &n) { return Ok(Some(Big(x.into(), !["int", "iint", "oint"].contains(&n.as_str())))); }
        if NAMES.split(' ').any(|x| x == n) { return Ok(Some(word(n))); }
        let b = Box::new;
        Ok(Some(match n.as_str() {
            "frac" | "dfrac" | "tfrac" | "cfrac" => Frac(b(self.arg()?), b(self.arg()?), true),
            "binom" => Fence("(".into(), b(Frac(b(self.arg()?), b(self.arg()?), false)), ")".into()),
            "sqrt" => {
                self.blank();
                let k = if self.has("[") {
                    self.i += 1;
                    let k = self.many(&|r| r.has("]"))?;
                    if self.at().is_none() { return Err(()); }
                    self.i += 1;
                    Some(b(k))
                } else { None };
                Root(b(self.arg()?), k)
            }
            "text" | "textrm" | "mathrm" | "operatorname" | "mathsf" | "textsf" | "texttt" | "mathtt" | "textit" | "mbox" => {
                if n == "operatorname" && self.has("*") { self.i += 1 }
                word(self.raw()?.replace("\\_", "_").replace("\\,", " ").replace("\\ ", " "))
            }
            "textbf" => Word(self.raw()?, Look::Bold),
            "mathbf" | "boldsymbol" | "bm" | "pmb" => bold(self.arg()?),
            "mathbb" => swap(self.arg()?, BOARD),
            "mathcal" | "mathscr" => swap(self.arg()?, CURLY),
            "mathit" | "mathnormal" => self.arg()?,
            "hat" | "widehat" | "bar" | "overline" | "vec" | "tilde" | "widetilde" | "dot" | "ddot" | "overrightarrow" | "underline" | "underbrace" | "overbrace" => {
                let m = match n.as_str() { "widehat" => "hat", "overline" => "bar", "overrightarrow" => "vec", "widetilde" => "tilde", x => x };
                Over(m.into(), b(self.arg()?))
            }
            "left" => {
                let l = self.delim()?;
                let a = self.many(&|r| r.has("\\right") && !r.has("\\rightarrow"))?;
                if !self.has("\\right") { return Err(()); }
                self.i += 6;
                Fence(l, b(a), self.delim()?)
            }
            "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr" | "biggl" | "biggr" | "limits" | "nolimits" | "displaystyle" | "textstyle" | "scriptstyle" | "nonumber" | "notag" | "!" | "\\" | "newline" => return Ok(None),
            "tag" | "label" => { self.raw()?; return Ok(None); }
            "," | ":" | ";" | " " | "thinspace" => word(" "),
            "quad" => word("\u{2003}"),
            "qquad" => word("\u{2003}\u{2003}"),
            "not" => match self.arg()? {
                Op(s, g) => Op(match s.as_str() { "=" => "≠".into(), "∈" => "∉".into(), _ => s + "\u{338}" }, g),
                x => x,
            },
            "begin" => { let k = self.raw()?; self.table(&k)? }
            _ => return Err(()), // 不认识的命令：整条照原文显示，不猜
        }))
    }
    fn table(&mut self, kind: &str) -> R<Mx> {
        let k = kind.trim_end_matches('*');
        if !["matrix", "pmatrix", "bmatrix", "Bmatrix", "vmatrix", "Vmatrix", "smallmatrix", "cases", "aligned", "align", "array", "gathered", "equation", "split"].contains(&k) { return Err(()); }
        if k == "array" { self.raw()?; }
        let end = format!("\\end{{{kind}}}");
        let mut rows: Vec<Vec<Mx>> = vec![vec![]];
        loop {
            let cell = self.many(&|r| r.has("&") || r.has("\\\\") || r.has("\\end") || r.has("\\hline"))?;
            if self.has("\\hline") { self.i += 6; continue; }
            rows.last_mut().unwrap().push(cell);
            if self.has("&") { self.i += 1 } else if self.has("\\\\") { self.i += 2; rows.push(vec![]) } else if self.has(&end) { self.i += end.chars().count(); break } else { return Err(()); }
        }
        if rows.len() > 1 && rows.last().unwrap().iter().all(|c| *c == Group(vec![])) { rows.pop(); }
        if rows.len() > 20 || rows.iter().any(|r| r.len() > 20) { return Err(()); }
        let m = Box::new(Mat(rows, ["cases", "aligned", "align", "split"].contains(&k)));
        let f = |l: &str, r: &str| Fence(l.into(), m.clone(), r.into());
        Ok(match k { "pmatrix" => f("(", ")"), "bmatrix" => f("[", "]"), "Bmatrix" => f("{", "}"), "vmatrix" => f("|", "|"), "Vmatrix" => f("‖", "‖"), "cases" => f("{", ""), _ => *m })
    }
}
fn bold(a: Mx) -> Mx {
    match a { Word(s, _) => Word(s, Look::Bold), Group(l) => Group(l.into_iter().map(bold).collect()), a => a }
}
fn swap(a: Mx, table: &'static str) -> Mx {
    match a {
        Word(s, look) => {
            let all = s.chars().all(|c| find(table, &c.to_string()).is_some());
            Word(s.chars().map(|c| find(table, &c.to_string()).map_or(c.to_string(), Into::into)).collect(), if all { Look::Plain } else { look })
        }
        Group(l) => Group(l.into_iter().map(|x| swap(x, table)).collect()),
        a => a,
    }
}
pub fn underneath(m: &Mx) -> bool {
    match m { Big(_, l) => *l, Word(s, _) => UNDER.contains(&s.as_str()), Over(k, _) => k.ends_with("brace"), _ => false }
}
/// 在等号、加减号后面断开，长的式子才能换行
pub fn pieces(m: &Mx) -> Vec<Mx> {
    let Group(l) = m else { return vec![m.clone()] };
    let (mut out, mut open) = (vec![vec![]], 0);
    for (k, x) in l.iter().enumerate() {
        out.last_mut().unwrap().push(x.clone());
        if let Op(s, gap) = x {
            if s == "(" || s == "[" { open += 1 } else if s == ")" || s == "]" { open -= 1 }
            if open == 0 && *gap >= 2 && out.last().unwrap().len() > 1 && k + 1 < l.len() { out.push(vec![]) }
        }
    }
    out.into_iter().map(group).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads() {
        assert_eq!(tex("x^2"), Some(Script(Box::new(var("x")), Some(Box::new(word("2"))), None)));
        for s in [r"\frac{QK^T}{\sqrt{d_k}}", r"\text{softmax}\left(\frac{a}{b}\right)V", r"\sum_{i=1}^{n} x_i^2", r"\begin{pmatrix}1&2\\3&4\end{pmatrix}", r"f''(x)", r"\sqrt[3]{x}", r"\hat{y}\in\mathbb{R}^n", r"\begin{cases}1&x>0\\0&\text{否则}\end{cases}", r"\int_0^1 x\,dx"] {
            assert!(tex(s).is_some(), "{s}");
        }
    }
    #[test]
    fn refuses() {
        for s in ["", r"\foo{x}", r"\frac{a}", "a}", "{a", r"\left(x", "a & b", "x^", r"\begin{pmatrix}1", &"{".repeat(60)] { assert_eq!(tex(s), None, "{s}"); }
    }
    #[test]
    fn breaks() {
        assert_eq!(pieces(&tex("y=ax^2+bx+c").unwrap()).len(), 4);
        assert_eq!(pieces(&tex("f(a+b)").unwrap()).len(), 1);
    }
}
