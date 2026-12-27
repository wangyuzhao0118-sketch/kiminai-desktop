//! 学习室用独立的离线 WebKit 窗口。只传选中的资料，不传服务器地址和配对信息。
use crate::store::Did;
use gpui::App;
use serde_json::{json, Value};
use std::{io::Write, process::{Command, Stdio}, sync::atomic::{AtomicBool, Ordering}};

static OPEN: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
const REVIEW: &str = "study:review";

fn run(request: Vec<u8>) -> Option<Value> {
    let path = std::env::current_exe().ok()?.with_file_name("KimiStudy");
    let mut child = Command::new(path).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    let wrote = child.stdin.take()?.write_all(&request);
    let result = child.wait_with_output().ok()?;
    if wrote.is_err() || !result.status.success() { return None }
    serde_json::from_slice(&result.stdout).ok()
}

pub fn open(owner: crate::Agent, kind: &str, body: &str, cx: &mut App) {
    open_at(owner, kind, body, "", cx)
}

pub fn open_at(owner: crate::Agent, kind: &str, body: &str, progress: &str, cx: &mut App) {
    let entity = owner.store(cx);
    if OPEN[owner as usize].swap(true, Ordering::AcqRel) {
        entity.update(cx, |s,cx| s.tell("学习室已经打开，切换到学习室窗口就能继续", cx));
        return
    }
    let s = entity.read(cx);
    let key = s.to.key.clone();
    let conv = s.conv.clone();
    let request = json!({"claude":owner.claude(),"theme":if crate::theme::preference(owner, cx.window_appearance(), cx).dark {"dark"} else {"light"},"reduce":s.reduced() || cx.reduce_motion() || crate::windows::reduced(),"kind":kind,"progress":progress, "body":body.chars().take(30000).collect::<String>(),
                         "habit":s.kept("study:habit").unwrap_or("{}"),"review":s.kept(REVIEW).unwrap_or("[]")});
    let (tx, rx) = futures::channel::oneshot::channel();
    std::thread::spawn(move || { let _ = tx.send(run(request.to_string().into_bytes())); });
    cx.spawn(async move |cx| {
        let reply = rx.await.ok().flatten();
        OPEN[owner as usize].store(false, Ordering::Release);
        entity.update(cx, |s,cx| {
            if !s.paired() || key != s.to.key { return }
            let Some(reply) = reply else { s.tell("学习室打开失败，请检查是否安装了完整的应用",cx); return };
            if let Some(habit) = reply["habit"].as_str().filter(|x| x.len() <= 120) {
                s.keep("study:habit",Some(habit.into()),cx);
            }
            if let Some(review) = reply["review"].as_str().filter(|x| x.len() <= 36000) {
                s.keep(REVIEW,Some(review.into()),cx);
            }
            if let Some(text) = reply["draft"].as_str().filter(|x| !x.is_empty() && x.chars().count() <= 6000) {
                if conv != s.conv { s.tell("当前会话已切换，学习问题没有填入",cx); return }
                cx.emit(Did::Type(text.into()));
            }
        });
    }).detach();
}

fn shape(s: &str) -> Option<(usize,usize)> {
    let a: Vec<Vec<i32>> = serde_json::from_str(s).ok()?;
    let cols = a.first()?.len();
    if !(1..=5).contains(&cols) || a.len() > 5 || a.iter().any(|l| l.len()!=cols || l.iter().any(|x| !(-99..=99).contains(x))) { return None }
    Some((a.len(),cols))
}

fn matrix(lines: &[&str]) -> bool {
    match lines {
        [a] | ["矩阵" | "消元" | "转置", a] => shape(a).is_some(),
        ["增广", a] => shape(a).is_some_and(|(_, n)| n > 1),
        ["分块", a] => shape(a).is_some_and(|(m, n)| m > 1 && n > 1),
        ["行列式" | "求逆", a] => shape(a).is_some_and(|(m, n)| m == n),
        ["特征向量" | "特征值" | "变换", a] => shape(a) == Some((2, 2)),
        [a, b] | ["乘法" | "代码", a, b] => matches!((shape(a),shape(b)),(Some((_,m)),Some((n,_))) if m==n),
        _ => false,
    }
}

pub fn valid(kind: &str, src: &str) -> bool {
    if src.trim().is_empty() || src.encode_utf16().count() > 12000 { return false }
    let lines: Vec<_> = src.lines().map(str::trim).filter(|s| !s.is_empty()).collect();
    let fields = |s:&str| {
        let mut n = 1;
        let mut word = false;
        for t in s.split_whitespace() {
            if matches!(t,"|"|"｜") {
                if !word { return 0 }
                n+=1;word=false;
            } else { word=true; }
        }
        if word { n } else { 0 }
    };
    match kind {
        "实验" => matches!(src.trim(),"导数"|"积分"|"极限"|"线性代数"|"概率"|"傅里叶级数"|"梯度下降"|"复数"),
        "代码" => src.encode_utf16().count() <= 6000 && src.lines().count() <= 160,
        "矩阵" => src.trim().lines().count()==lines.len() && matrix(&lines),
        "概念" => lines.len()<=40 && lines.iter().all(|s| fields(s)==2 && s.split(['|','｜']).next().unwrap().trim().encode_utf16().count()<=32),
        "推导" => (2..=16).contains(&lines.len()) && fields(lines[0])==1 && lines[1..].iter().all(|s| (3..=5).contains(&fields(s))),
        "反例" => (2..=11).contains(&lines.len()) && fields(lines[0])==1 && lines[1..].iter().all(|s| fields(s)==3),
        _=>false,
    }
}

#[test]
fn study_cards() {
    use crate::md::card;
    for (mode, s) in [("代码","if True:\n    print(2)"),("推导","x+x\n2x | 合并 | 同类项"),("矩阵","[[1,2]]\n[[1],[2]]"),("实验","导数"),("概念","导数 | 变化率"),("反例","结论\n条件 | 反例 | 原因")] {
        let b=card(&format!("学习 {mode}"),s).unwrap();
        assert_eq!(b.rows[0][0],s);
    }
    for op in ["矩阵","增广","分块","转置","消元","行列式","求逆","特征向量","变换"] {
        assert!(card("学习 矩阵",&format!("{op}\n[[1,2],[3,4]]")).is_some());
    }
    assert!(card("学习 矩阵","代码\n[[1,2]]\n[[1],[2]]").is_some());
    for bad in ["增广\n[[0]]","求逆\n[[1,2]]","特征向量\n[[0]]","代码\n[[1]]","分块\n[[1]]"] {
        assert!(card("学习 矩阵",bad).is_none());
    }
    assert!(card("学习 矩阵","[[1,2]]\n[[3]]").is_none());
    assert!(card("学习 推导","a\nb | 原因").is_none());
    assert!(card("学习 实验","未知").is_none());
}
