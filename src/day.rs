//! 日期和时刻，只用本地时间。
use std::time::{SystemTime, UNIX_EPOCH};

/// 截止写在话里：“今晚 23:59”“12月28日”“下周三”。base 是发这句话的那天
pub fn due(s: &str, base: i64) -> Option<i64> {
    let c: Vec<char> = s.chars().collect();
    let digits = |i: usize, most: usize| { let n = c[i.min(c.len())..].iter().take(most).take_while(|x| x.is_ascii_digit()).count(); c[i.min(c.len())..i.min(c.len()) + n].iter().collect::<String>().parse::<i64>().ok().map(|v| (v, i + n)) };
    let good = |y: i64, m: i64, d: i64| { let n = days(y, m, d); ((1..=12).contains(&m) && date(n) == (y, m, d)).then_some(n) };
    let (y0, ..) = date(base);
    for i in 0..c.len() {
        if !c[i].is_ascii_digit() || i > 0 && c[i - 1].is_ascii_digit() { continue; }
        let Some((a, j)) = digits(i, 4) else { continue };
        let sep = |j: usize, l: &str| c.get(j).is_some_and(|x| l.contains(*x));
        if j - i == 4 && sep(j, "-/.年") && let Some((m, k)) = digits(j + 1, 2) && sep(k, "-/.月") && let Some((d, _)) = digits(k + 1, 2) && let Some(n) = good(a, m, d) { return Some(n); }
        if j - i <= 2 && sep(j, "月") && let Some((d, _)) = digits(j + 1, 2) && let Some(n) = good(y0, a, d) { return Some(if n < base - 180 { good(y0 + 1, a, d)? } else { n }); }
    }
    for (k, w) in [("今天", 0), ("今晚", 0), ("今日", 0), ("明天", 1), ("明晚", 1), ("明早", 1), ("后天", 2)] { if s.contains(k) { return Some(base + w); } }
    let i = c.iter().position(|x| *x == '周')?;
    let w = "一二三四五六日天".chars().position(|x| Some(&x) == c.get(i + 1))?.min(6) as i64;
    let mon = base - (base + 3).rem_euclid(7);
    let next = i > 0 && c[i - 1] == '下';
    let n = mon + w + if next { 7 } else { 0 };
    Some(if n < base { n + 7 } else { n })
}
/// 1970-01-01 起的第几天
pub fn days(y: i64, m: i64, d: i64) -> i64 { let y = if m <= 2 { y - 1 } else { y }; let e = y.div_euclid(400); let o = y - e * 400; let n = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1; e * 146_097 + o * 365 + o / 4 - o / 100 + n - 719_468 }
pub fn date(n: i64) -> (i64, i64, i64) { let z = n + 719_468; let e = z.div_euclid(146_097); let o = z - e * 146_097; let y = (o - o / 1460 + o / 36_524 - o / 146_096) / 365; let d = o - (365 * y + y / 4 - y / 100); let p = (5 * d + 2) / 153; let m = if p < 10 { p + 3 } else { p - 9 }; (y + e * 400 + (m <= 2) as i64, m, d - (153 * p + 2) / 5 + 1) }
/// 几点几分；m 是从零点起的分钟
pub fn clock(m: i64) -> String { format!("{:02}:{:02}", m / 60, m % 60) }
/// 只写日期，不是今年的带上年份
pub fn stamp(n: i64, today: i64) -> String { let (y, m, d) = date(n); if y == date(today).0 { format!("{m}月{d}日") } else { format!("{y}/{m}/{d}") } }
pub fn now() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |d| d.as_secs_f64()) }
/// 本地的（第几天，这一天的第几分钟）
pub fn local(at: f64) -> (i64, i64) {
    let t = at as libc::time_t;
    let mut o: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut o) }; // SAFETY: 两个指针都指向本地变量
    (days(o.tm_year as i64 + 1900, o.tm_mon as i64 + 1, o.tm_mday as i64), o.tm_hour as i64 * 60 + o.tm_min as i64)
}
fn week(n: i64) -> char { "四五六日一二三".chars().nth(n.rem_euclid(7) as usize).unwrap() }
pub fn day_text(n: i64) -> String { let (_, m, d) = date(n); format!("{m}月{d}日（周{}）", week(n)) }
/// 今天、明天这样的说法
pub fn near(n: i64, today: i64) -> &'static str { match n - today { -1 => "昨天", 0 => "今天", 1 => "明天", 2 => "后天", _ => "" } }

/// “2026-12-27 08:00”拆成（第几天，第几分钟）
pub fn split(s: &str) -> (Option<i64>, Option<i64>) {
    let n = |a: &str| a.parse::<i64>().ok();
    let d = (s.len() >= 10).then(|| Some(days(n(&s[..4])?, n(&s[5..7])?, n(&s[8..10])?))).flatten();
    let c = (s.len() != 10 && s.len() >= 5).then(|| { let c = &s[s.len() - 5..]; Some(n(&c[..2])? * 60 + n(&c[3..])?) }).flatten();
    (d, c)
}
pub fn join(d: Option<i64>, c: Option<i64>) -> String {
    let d = d.map(|d| { let (y, m, d) = date(d); format!("{y:04}-{m:02}-{d:02}") });
    let c = c.map(|c| format!("{:02}:{:02}", c / 60, c % 60));
    [d, c].into_iter().flatten().collect::<Vec<_>>().join(" ")
}
/// 认出“2026-12-27 08:00”“2026年12月27日（周日）8:00”“08:00”，写成一样的格式
pub fn moment(s: &str) -> Option<String> {
    let c: Vec<char> = s.trim().chars().collect();
    let mut i = 0;
    let num = |i: &mut usize, a: usize, b: usize| -> Option<i64> { let n = c[*i..].iter().take(b).take_while(|x| x.is_ascii_digit()).count(); if n < a { return None; } let v = c[*i..*i + n].iter().collect::<String>().parse().ok()?; *i += n; Some(v) };
    let one = |i: &mut usize, set: &str| { let ok = c.get(*i).is_some_and(|x| set.contains(*x)); if ok { *i += 1 } ok };
    let mut d = None;
    if c.len() >= 8 && c[..4].iter().all(char::is_ascii_digit) {
        let y = num(&mut i, 4, 4)?; if !one(&mut i, "-/.年") { return None; }
        let m = num(&mut i, 1, 2)?; if !one(&mut i, "-/.月") { return None; }
        let q = num(&mut i, 1, 2)?; one(&mut i, "日");
        let n = days(y, m, q); if !(1..=12).contains(&m) || date(n) != (y, m, q) { return None; }
        d = Some(n);
        let mut k = i; while c.get(k).is_some_and(|x| x.is_whitespace()) { k += 1 }
        one(&mut k, "（(");
        let w = if c.get(k) == Some(&'周') { 1 } else if c.get(k) == Some(&'星') && c.get(k + 1) == Some(&'期') { 2 } else { 0 };
        if w > 0 { k += w; if !one(&mut k, "一二三四五六日天") { return None; } one(&mut k, "）)"); i = k }
        while c.get(i).is_some_and(|x| x.is_whitespace() || *x == 'T') { i += 1 }
    }
    let mut t = None;
    if i < c.len() { let h = num(&mut i, 1, 2)?; if !one(&mut i, ":：") { return None; } let m = num(&mut i, 2, 2)?; if h > 23 || m > 59 || i < c.len() { return None; } t = Some(h * 60 + m) }
    (d.is_some() || t.is_some()).then(|| join(d, t))
}
/// 2026-12-27 08:00 → 12月27日（周日）08:00
pub fn say(s: &str) -> String { let (d, _) = split(s); match d { Some(d) => day_text(d) + s[10..].trim(), None => s.into() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_days() { for n in [-800_000, -1, 0, 59, 60, 20_813, 1_000_000] { let (y, m, d) = date(n); assert_eq!(days(y, m, d), n); } assert_eq!(date(0), (1970, 1, 1)); }
    #[test]
    fn reads_due() {
        let b = days(2026, 12, 25); // 周五
        for (s, n) in [("今晚 23:59", 0), ("明天中午", 1), ("2026-12-28 14:00", 3), ("12月31日前", 6), ("2027年1月3日", 9), ("1月2日", 8), ("周五", 0), ("周三 14:00", 5), ("下周一", 3), ("本周日", 2)] { assert_eq!(due(s, b), Some(b + n), "{s}"); }
        for s in ["", "没写", "尽快", "13月40日", "第 3 周", "12:30", "周末", "3"] { assert_eq!(due(s, b), None, "{s}"); }
    }
    #[test]
    fn reads_moments() {
        assert_eq!(moment("2026-12-27 8:05").as_deref(), Some("2026-12-27 08:05"));
        assert_eq!(moment("2026/2/28").as_deref(), Some("2026-02-28"));
        assert_eq!(moment("9：30").as_deref(), Some("09:30"));
        for s in ["2026-02-30", "25:00", "8点", "", "2026-12-27 早上", "12345678"] { assert_eq!(moment(s), None, "{s}"); }
        assert_eq!(say("2026-12-27 08:00"), "12月27日（周日）08:00");
        assert_eq!(split("2026-12-27"), (Some(days(2026, 12, 27)), None));
    }
    #[test]
    fn stamps() {
        let today = days(2027, 1, 3);
        assert_eq!((stamp(days(2027, 1, 1), today), stamp(days(2026, 12, 25), today), clock(8 * 60 + 5)), ("1月1日".into(), "2026/12/25".into(), "08:05".into()));
    }
}
