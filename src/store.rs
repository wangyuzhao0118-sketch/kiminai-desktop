//! 每位助理各有一个 Store，配对凭据共用，聊天、审批和卡片状态分开。
use crate::{day, md::flat, net::{self, Fail, To}, flag};
use gpui::{App, AppContext, Context, Entity, EventEmitter, Global, Task};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, HashMap, HashSet, VecDeque}, path::PathBuf, sync::Arc, time::Duration};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileInfo { pub name: String, pub path: String, pub size: Option<u64>, pub mtime: i64, pub image: bool }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item { pub signature:u64, pub peer: Option<Peer>, pub model: String, pub id: i64, pub role: String, pub text: String, pub steps: Vec<String>, pub files: Vec<FileInfo>, pub at: f64, pub star: bool }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Approval { pub id: String, pub title: String, pub note: String, pub fields: Vec<(String, String)>, pub body: String }
#[derive(Clone, Debug)]
pub struct Pending { pub mode: &'static str, pub files: Vec<(String, String)>, pub id: String, pub text: String, pub base: i64, pub conv: Option<String>, pub sent: bool, pub error: Option<String> }
#[derive(Clone, Debug)]
pub struct Talk { pub id: String, pub title: String, pub at: f64 }
/// 一条待办；id 是空的就是旧版的服务端给的，只能看
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Todo { pub id: String, pub text: String, pub due: String, pub from: String, pub quote: String, pub day: i64 }
/// 搜到的一句话
#[derive(Clone, Debug, PartialEq)]
pub struct Said { pub conv: String, pub title: String, pub id: i64, pub mine: bool, pub day: i64, pub cut: String }

pub fn s(v: &Value) -> String { v.as_str().unwrap_or("").into() }
pub fn list<T>(v: &Value, f: impl Fn(&Value) -> T) -> Vec<T> { v.as_array().map_or(vec![], |l| l.iter().map(f).collect()) }
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Peer { pub id: String, pub label: String }
fn peer(owner: crate::Agent, v: &Value) -> Option<Peer> {
    let id = s(&v["ref"]);
    let n = v["count"].as_u64()?;
    if v["source"] != owner.other().name() || !(1..=3).contains(&n) || id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let at = v["at"].as_f64()?;
    if !(1.0..4.0e9).contains(&at) { return None; }
    let (d, m) = day::local(at);
    let (_, month, date) = day::date(d);
    let label = format!("查阅了 {} 的 {n} 段对话  ·  {month}月{date}日 {:02}:{:02}  ›", owner.other().name(),m/60, m%60);
    Some(Peer {id, label})
}
pub fn item(owner: crate::Agent, v: &Value) -> Item { let mut i=Item { signature:0, peer: peer(owner, &v["peer"]), model: s(&v["model"]), id: v["id"].as_i64().unwrap_or(0), role: s(&v["role"]), text: s(&v["text"]), steps: list(&v["steps"], s), files: list(&v["files"], file), at: v["at"].as_f64().unwrap_or(0.), star: v["star"].as_bool().unwrap_or(false) };i.signature=crate::chat::sign(&i,false);i }
fn todos(v: &Value) -> Vec<Todo> {
    let mut l = list(v, |t| Todo { id: s(&t["id"]), text: s(&t["text"]), due: Some(s(&t["due"])).filter(|d| d != "没写").unwrap_or_default(), from: s(&t["from"]), quote: s(&t["quote"]), day: day::split(&s(&t["day"])).0.unwrap_or(0) });
    l.sort_by_key(|t| t.until().unwrap_or(i64::MAX)); l // 急的在最上面，没写截止的照原来的顺序
}
impl Todo {
    /// 截止是哪天；“今晚”“周三”从发消息那天算起
    pub fn until(&self) -> Option<i64> { if self.due.is_empty() { return None; } let base = self.from.match_indices("20").find_map(|(i, _)| self.from.get(i..i + 10).filter(|x| x.is_ascii()).and_then(|x| day::split(x).0)).unwrap_or(self.day); if base == 0 { None } else { day::due(&self.due, base) } }
}
pub fn said(v: &Value) -> Vec<Said> { list(&v["items"], |x| Said { conv: s(&x["conv"]), title: s(&x["title"]), id: x["id"].as_i64().unwrap_or(0), mine: x["role"] != "her", day: day::split(&s(&x["day"])).0.unwrap_or(0), cut: s(&x["cut"]) }) }
pub fn file(f: &Value) -> FileInfo { FileInfo { name: s(&f["name"]), path: s(&f["path"]), size: f["size"].as_u64(), mtime: f["mtime"].as_f64().unwrap_or(0.) as i64, image: f["image"].as_bool().unwrap_or(false) } }
pub fn talks(v: &Value) -> Vec<Talk> { list(&v["items"], |t| Talk { id: s(&t["id"]), title: s(&t["title"]), at: t["at"].as_f64().unwrap_or(0.) }) }
fn approval(v: &Value) -> Option<Approval> { v.is_object().then(|| Approval { id: s(&v["id"]), title: s(&v["title"]), note: s(&v["note"]), fields: list(&v["fields"], |f| (s(&f[0]), s(&f[1]))), body: s(&v["body"]) }) }
pub fn merge(old: Vec<Item>, since: i64, new: Vec<Item>) -> Vec<Item> { if since <= 0 { new } else { old.into_iter().filter(|i| i.id < since).chain(new).collect() } }

/// 敬礼 1 秒 → 写字 → 30 秒后敲电脑；做完吃一分钟西瓜 → 喝茶 → 15 分钟后睡觉
#[derive(Clone, Debug, Default)]
pub struct Times { status: String, received: f64, started: f64, finished: f64, since: f64 }
impl Times {
    pub fn next(&mut self, status: &str, now: f64, last: f64) {
        if status == self.status { return; }
        let was = std::mem::replace(&mut self.status, status.into());
        if was.is_empty() || was == "off" { *self = Times { status: status.into(), received: 0., started: if status == "working" { last } else { 0. }, finished: if status == "idle" { last } else { 0. }, since: if status == "idle" { last } else { now } }; return; }
        if status == "working" && was != "blocked" { self.received = now; self.started = now }
        if status == "idle" { self.finished = now }
        self.since = now;
    }
    pub fn mood(&self, now: f64) -> &'static str {
        match self.status.as_str() {
            "blocked" => "received",
            "working" => if now - self.received < 1. { "received" } else if now - self.started < 30. { "working" } else { "busy" },
            "idle" => if now - self.finished < 60. { "done" } else if now - self.since < 900. { "idle" } else { "sleeping" },
            _ => "sleeping",
        }
    }
}

/// Type：把一段话放进输入框，等你接着写；Back：把没发出去的话拿回来
pub enum Did { Delegated(String), StudyScroll(f32), StudyAside(String), Type(String), Back(String, Vec<(String, String)>), Sent }
#[derive(Clone)]
pub enum Pic { Wait, Bad, Got(Arc<gpui::Image>) }
#[derive(Clone)]
pub struct Job { pub at: i64, pub id: String, pub name: String, pub status: String, pub active: bool, pub result: String }
fn job(v: &Value) -> Job {
    Job { at: v["finished"].as_i64().unwrap_or(0).max(v["at"].as_i64().unwrap_or(0)), id: s(&v["id"]), name: s(&v["name"]), status: s(&v["status"]), active: v["active"].as_bool().unwrap_or(false), result: s(&v["text"]) }
}
pub struct Store {
    pub activity: Value,
    pub jobs: Option<Vec<Job>>, pub submitting: bool,
    pub mode: &'static str,
    pub to: To, pub online: bool, pub loaded: bool, pub status: String, pub conv: Option<String>, pub title: String,
    pub items: Vec<Item>, pub approval: Option<Approval>, pub hidden: Option<String>, pub deciding: bool, pub older: bool, pub loading: bool, pub moving: bool, pub pending: Vec<Pending>,
    pub mood: &'static str, pub halted: bool, pub notice_action:Option<(&'static str,Box<dyn FnOnce(&mut Store,&mut Context<Store>)>)>, pub notice: Option<(String, u64)>, pub talks: Option<Vec<Talk>>,
    /// 每天说了几句、收藏了哪几条；服务端上还是旧版时一直是 None，那几个按钮就不出现。past：别的会话里你说过的话；beat：左栏每刷新一次加一
    pub days: Option<BTreeMap<i64, i64>>, pub stars: Option<HashSet<(String, i64)>>, pub past: HashMap<String, BTreeMap<i64, String>>, pub beat: u64,
    pub upcoming: Vec<(String,String)>, agenda_rev: u64,
    pub pairing: bool, pub claiming: bool, pub why: String, pub todo: Vec<Todo>, pub done: Vec<Todo>, pub busy_file: HashSet<String>, pub pics: HashMap<String, Pic>,
    link_stamp: Option<std::time::SystemTime>, times: Times, rev: String, dir: PathBuf, kept: HashMap<String, String>, order: VecDeque<String>, ticking: usize, saving: Option<Task<()>>, sync: Option<Task<()>>, told: u64,
}
impl EventEmitter<Did> for Store {}

// Only a completed answer following a user turn. Polls and older history stay quiet.
fn ready(items:&[Item],previous:i64,status:&str) -> bool {
    let Some(last)=items.last() else{return false};
    if last.role!="her" || last.text.trim().is_empty() {return false}
    status=="working" || (status=="idle" && last.id>previous &&
        items.iter().rev().skip(1).take_while(|x|x.id>=previous).any(|x|x.role=="me"))
}

#[test]
fn feedback_only_after_answer(){
    let make=|id,role:&str| Item{id,role:role.into(),text:"ok".into(),..Default::default()};
    let pair=[make(1,"me"),make(2,"her")];
    assert!(ready(&pair,2,"working"));
    assert!(ready(&pair,1,"idle"));
    assert!(!ready(&pair,2,"idle"));
    assert!(!ready(&pair[..1],1,"working"));
    assert!(!ready(&pair,1,"unavailable"));
}
struct Here([Entity<Store>; 2]);
impl Global for Here {}
impl crate::Agent {
    pub fn store(self, cx: &App) -> Entity<Store> { cx.global::<Here>().0[self as usize].clone() }
}

pub(crate) fn save(p: &PathBuf, v: &Value) -> std::io::Result<()> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let t = p.with_extension(format!("{}.new",std::process::id()));
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&t)?;
    f.write_all(v.to_string().as_bytes())?; f.sync_all()?;
    std::fs::rename(t, p)
}
pub(crate) fn load(p: PathBuf) -> Value { std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null) }

pub fn setup() {
    if let Ok(path)=std::env::current_exe() {
        let _=std::process::Command::new(path.with_file_name("KimiSetup")).spawn();
    }
}
fn preferred_mode() -> &'static str {
    if load(crate::windows::dir().join("host-config.json"))["model"]=="helium" {"helium"} else {"neon"}
}
impl Store {
    pub fn start(cx: &mut App) {
        let stores = crate::Agent::ALL.map(|owner| Self::connect(owner, cx));
        cx.set_global(Here(stores));
    }
    fn connect(owner: crate::Agent, cx: &mut App) -> Entity<Self> {
        // 测试时用另一个文件夹，不碰真的配对
        let dir = crate::windows::dir();
        std::fs::create_dir_all(&dir).ok();
        let (link, cards) = (load(dir.join("mini.json")), load(dir.join(owner.cards())));
        let (mut kept, mut order) = (HashMap::new(), VecDeque::new());
        for x in list(&cards, |x| (s(&x[0]), s(&x[1]))) { order.push_back(x.0.clone()); kept.insert(x.0, x.1); }
        let me = cx.new(|cx| {
            let mut me = Store { link_stamp:None, activity:Value::Null, upcoming:Vec::new(), agenda_rev:0, jobs: None, submitting: false, mode: preferred_mode(), to: To { owner, host: s(&link["host"]), key: s(&link["key"]) }, online: true, loaded: false, status: String::new(), conv: None, title: String::new(), items: vec![], approval: None, hidden: None, deciding: false, older: false, loading: false, moving: false, pending: vec![], mood: "sleeping", halted: false, notice_action:None, notice: None, talks: None, days: None, stars: None, past: HashMap::new(), beat: 0, pairing: false, claiming: false, why: String::new(), todo: vec![], done: vec![], busy_file: HashSet::new(), pics: HashMap::new(), times: Times::default(), rev: String::new(), dir, kept, order, ticking: 0, saving: None, sync: None, told: 0 };
            me.restart(cx);
            if flag("fake") && !owner.claude() && !me.paired() { me.claim(cx) }
            me
        });
        let w = me.downgrade();
        cx.spawn(async move |cx| loop { // 表情自己会变：写字 → 敲电脑、喝茶 → 睡觉
            cx.background_executor().timer(Duration::from_millis(1200)).await;
            if w.update(cx, |s, cx| { s.check_pairing(cx); let m = s.face(); if m != s.mood { s.mood = m; cx.notify() } }).is_err() { return; }
        }).detach();
        me
    }
    fn check_pairing(&mut self, cx: &mut Context<Self>) {
        let path=self.dir.join("mini.json");
        if self.pairing { return }
        let changed = std::fs::metadata(&path).and_then(|m|m.modified()).ok();
        if changed == self.link_stamp { return }
        self.link_stamp = changed;
        let link=load(path.clone());
        let key=s(&link["key"]);
        if key==self.to.key || (key.is_empty() && !matches!(path.try_exists(),Ok(false))) { return }
        self.to=To {owner:self.to.owner,host:s(&link["host"]),key};
        self.keep("study:review",None,cx);
        self.clear();
        self.restart(cx);
        cx.notify();
    }
    fn face(&self) -> &'static str { let m = self.times.mood(day::now()); if m == "done" && self.halted { "idle" } else { m } }
    pub fn paired(&self) -> bool { !self.to.key.is_empty() }
    pub fn busy(&self) -> bool { self.status == "working" || self.status == "blocked" || self.pending.iter().any(|p| p.error.is_none()) }
    /// 卡片上改过的字、勾的几个、拨的时间，只记在这台电脑上，留最近 500 条
    pub fn kept(&self, k: &str) -> Option<&str> { self.kept.get(k).map(String::as_str) }
    pub fn keep(&mut self, k: &str, v: Option<String>, cx: &mut Context<Self>) {
        self.order.retain(|x| x != k);
        match v { Some(v) => { self.kept.insert(k.into(), v); self.order.push_back(k.into()); while self.order.len() > 500 { if let Some(o) = self.order.pop_front() { self.kept.remove(&o); } } } None => { self.kept.remove(k); } }
        self.saving = Some(cx.spawn(async move |me, cx| { cx.background_executor().timer(Duration::from_millis(300)).await; me.update(cx, |s, _| s.write_cards()).ok(); }));
        cx.notify()
    }
    pub fn write_cards(&self) { let l: Vec<Value> = self.order.iter().map(|k| json!([k, self.kept[k]])).collect(); save(&self.dir.join(self.to.owner.cards()), &Value::Array(l)).ok(); }
    pub fn tell(&mut self, t: impl Into<String>, cx: &mut Context<Self>) {
        self.told += 1; let n = self.told;
        self.notice_action=None; self.notice = Some((t.into(), n)); cx.notify();
        cx.spawn(async move |me, cx| { cx.background_executor().timer(Duration::from_millis(3600)).await; me.update(cx, |s, cx| if s.notice.as_ref().is_some_and(|x| x.1 == n) { s.notice = None; s.notice_action=None; cx.notify() }).ok(); }).detach();
    }

    // ---------- 配对 ----------
    /// 显式连接所选服务，配对码不进入命令行参数。
    pub fn claim(&mut self, cx: &mut Context<Self>) {
        if self.pairing || self.claiming { return; }
        self.claiming = true; self.why.clear(); cx.notify();
        let fake = flag("fake").then(|| self.dir.join("claim.sh"));
        let ask = cx.background_executor().spawn(async move {
            use std::process::{Command, Stdio};
            let mut c = match fake { Some(p) => { let mut c = Command::new("/bin/sh"); c.arg(p); c } None => {
                let mut c=Command::new("/usr/bin/python3");
                let path=std::env::current_exe().map_err(|_| "请重新打开 App".to_string())?;
                c.arg("-B").arg(path.parent().unwrap().join("../Resources/Core/manage.py")).arg("claim"); c
            } };
            let o = c.stdin(Stdio::null()).output().map_err(|_| "请先安装命令行工具".to_string())?;
            if !o.status.success() { return Err(String::from_utf8_lossy(&o.stderr).trim().chars().take(96).collect::<String>()); }
            let v: Value = serde_json::from_slice(&o.stdout).map_err(|_| "服务没有回应".to_string())?;
            let (h, c) = (s(&v["url"]), s(&v["code"]));
            if h.is_empty() || c.is_empty() { Err(Some(s(&v["error"])).filter(|e| !e.is_empty()).unwrap_or("服务端没有给出配对码".into())) } else { Ok((h, c)) }
        });
        cx.spawn(async move |me, cx| {
            let r = ask.await;
            me.update(cx, |s, cx| { if s.paired() { s.claiming = false } else { match r { Ok((h, c)) => s.pair(&h, &c, cx), Err(e) => { s.claiming = false; s.why = e } } } cx.notify() }).ok();
        }).detach();
    }
    pub fn pair(&mut self, host: &str, code: &str, cx: &mut Context<Self>) {
        if self.pairing { return; }
        let Some(host) = net::clean_host(host, self.claiming || flag("fake")) else { self.claiming = false; return self.tell("请填写服务设置里显示的 Tailscale 地址", cx) };
        if code.chars().filter(char::is_ascii_alphanumeric).count() != 8 { return self.tell("配对码是 8 位字母和数字", cx); }
        self.pairing = true; cx.notify();
        let ask = net::json(To { owner: self.to.owner, host: host.clone(), key: String::new() }, "/v1/pair".into(), Some(json!({ "code": code, "name": "Mac 桌面版", "local": host.starts_with("127.0.0.1:") && !flag("fake") })), 20);
        cx.spawn(async move |me, cx| {
            let r = ask.await;
            me.update(cx, |s, cx| {
                s.pairing = false; s.claiming = false;
                match r.map(|v| self::s(&v["key"])) {
                    Ok(key) if !key.is_empty() => {
                        if save(&s.dir.join("mini.json"), &json!({ "host": host, "key": key })).is_err() { return s.tell("存不下配对信息，看看磁盘是不是满了", cx); }
                        s.to = To { owner: s.to.owner, host, key }; s.clear(); s.restart(cx)
                    }
                    Ok(_) => s.tell("服务端没有给出钥匙，再试一次", cx),
                    Err(e) => s.tell(e.text, cx),
                }
                cx.notify()
            }).ok();
        }).detach();
    }
    fn clear(&mut self) { self.notice=None; self.notice_action=None; self.activity=Value::Null; self.upcoming.clear(); self.agenda_rev+=1; self.jobs = None; self.mode = preferred_mode(); self.rev.clear(); self.conv = None; self.items.clear(); self.approval = None; self.deciding = false; self.status.clear(); self.times = Times::default(); self.loaded = false; self.online = true; self.older = false; self.pending.clear(); self.talks = None; self.days = None; self.stars = None; self.past.clear(); self.pics.clear(); }
    pub fn forget(&mut self, why: &str, cx: &mut Context<Self>) { if load(self.dir.join("mini.json"))["key"]==self.to.key { std::fs::remove_file(self.dir.join("mini.json")).ok(); } self.keep("study:review", None, cx); self.to.key.clear(); self.sync = None; self.clear(); self.tell(why, cx) }

    // ---------- 实时同步 ----------
    pub fn restart(&mut self, cx: &mut Context<Self>) {
        self.sync = None;
        if !self.paired() { return; }
        self.sync = Some(cx.spawn(async move |me, cx| {
            let mut pause = 500;
            loop {
                let Ok((to, path)) = me.read_with(cx, |s, _| {
                    let since = s.items.iter().rev().find(|i| i.role == "me").map_or(0, |i| i.id);
                    (s.to.clone(), format!("/v1/sync?conv={}&since={since}&rev={}&wait={}", net::quote(s.conv.as_deref().unwrap_or("")), net::quote(&s.rev), if s.online { 25 } else { 0 }))
                }) else { return };
                let is_claude = to.owner.claude();
                match net::json(to, path, None, 40).await {
                    Ok(v) => { pause = 500; if me.update(cx, |s, cx| s.take(&v, cx)).is_err() { return; } }
                    Err(e) if e.code == 401 => { me.update(cx, |s, cx| s.forget("这台电脑没有配对，或已经被移除", cx)).ok(); return; }
                    Err(e) if e.code == 404 && is_claude => {
                        me.update(cx, |s,cx| { s.online=false; s.status="unavailable".into(); cx.notify() }).ok();
                        return;
                    }
                    Err(_) => {
                        if me.update(cx, |s, cx| { s.online = false; s.rev.clear(); cx.notify() }).is_err() { return; }
                        cx.background_executor().timer(Duration::from_millis(pause)).await;
                        pause = (pause * 2).min(8000);
                    }
                }
            }
        }));
    }
    fn take(&mut self, v: &Value, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.online, true);
        self.rev = s(&v["rev"]);
        if v["plans"].is_array() {
            let last=self.upcoming.clone();
            self.take_agenda(&v["plans"]);
            if self.upcoming != last { self.beat+=1;cx.notify(); }
        }
        if v["same"].as_bool() == Some(true) { if !was { cx.notify() } return; }
        let conv = Some(s(&v["conv"])).filter(|c| !c.is_empty());
        self.jobs = v["background"].is_array().then(|| list(&v["background"], job));
        let same = conv == self.conv;
        if !same && self.conv.is_some() { self.mode = preferred_mode(); }
        let since = if same { v["since"].as_i64().unwrap_or(0) } else { 0 };
        let incoming=list(&v["items"], |v| item(self.to.owner, v));
        // A bounded full sync after reconnect must not drop pages the
        // reader already fetched from the same conversation.
        let mut start=since;
        if same && since<=0 && v["older"]==true
            && let (Some(first),Some(tail))=(self.items.first(),incoming.first())
            && first.id<tail.id && self.items.iter().any(|i|i.id==tail.id) {
            start=tail.id;
        }
        let previous=self.items.last().map(|row|row.id).unwrap_or(-1);
        self.items=merge(if same {std::mem::take(&mut self.items)} else {vec![]},start,incoming);
        if start<=0 {self.older=v["older"].as_bool().unwrap_or(false)}
        self.conv = conv; self.title = s(&v["title"]);
        let a = approval(&v["approval"]);
        if a.as_ref().map(|a| &a.id) != self.approval.as_ref().map(|a| &a.id) { self.deciding = false }
        self.approval = a;
        let status = s(&v["status"]);
        if !self.loaded || !same || status == "idle" && self.status != "idle" { self.refresh_side(cx) }
        if status == "working" && self.status != "blocked" && self.status != "working" { self.halted = false }
        if self.loaded && was && same && self.conv.is_some() && !self.halted && status=="idle"
            && ready(&self.items,previous,&self.status) && self.to.owner.visible(cx) {
            crate::sound::role(self.to.owner,"ready");
        }
        self.status = status;
        self.times.next(&self.status, day::now(), self.items.last().map_or(0., |i| i.at));
        self.mood = self.face(); self.loaded = true;
        self.settle(); cx.notify()
    }
    /// 已经出现在聊天里的，不用再显示成“已送到”
    fn settle(&mut self) { let (items, conv) = (&self.items, &self.conv); self.pending.retain(|p| !(p.sent && (p.conv != *conv || items.iter().any(|i| i.role == "me" && i.id > p.base && flat(&i.text) == flat(&p.text))))) }
    /// 做一件事，出错就在底部提示
    fn act(&mut self, path: &str, body: Option<Value>, wait: u64, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, Result<Value, Fail>, &mut Context<Self>) + 'static) {
        let ask = net::json(self.to.clone(), path.into(), body, wait);
        cx.spawn(async move |me, cx| { let r = ask.await; me.update(cx, |s, cx| { if let Err(e) = &r { if e.code == 401 { s.forget("这台电脑没有配对，或已经被移除", cx) } else { s.tell(e.text.clone(), cx) } } done(s, r, cx); cx.notify() }).ok(); }).detach();
    }
    pub fn more(&mut self, cx: &mut Context<Self>) {
        let (Some(first), false) = (self.items.first().map(|i| i.id), self.loading) else { return };
        self.loading = true; let conv = self.conv.clone(); cx.notify();
        self.act(&format!("/v1/older?conv={}&before={first}", net::quote(conv.as_deref().unwrap_or(""))), None, 20, cx, move |s, r, _| {
            s.loading = false;
            if let Ok(v) = r && s.conv == conv && s.items.first().is_some_and(|i| i.id == first) { let mut l = list(&v["items"], |v| item(s.to.owner, v)); l.append(&mut s.items); s.items = l; s.older = v["older"].as_bool().unwrap_or(false) }
        });
    }

    // ---------- 说话 ----------
    pub fn send(&mut self, text: &str, cx: &mut Context<Self>) { self.send_with(text, vec![], cx) }
    /// files：已经传到服务端的文件，名字和位置
    pub fn send_with(&mut self, text: &str, files: Vec<(String, String)>, cx: &mut Context<Self>) {
        let id = net::uuid();
        let text = if text.trim().is_empty() { "看看这些文件" } else { text };
        self.pending.push(Pending { mode: self.mode, files, id: id.clone(), text: text.trim().into(), base: self.items.last().map_or(-1, |i| i.id), conv: self.conv.clone(), sent: false, error: None });
        self.halted = false; cx.emit(Did::Sent); self.deliver(id, cx)
    }
    pub fn deliver(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(p) = self.pending.iter_mut().find(|p| p.id == id) else { return };
        p.error = None; cx.notify();
        let mut body = json!({ "id": id, "conv": p.conv, "text": p.text, "files": p.files.iter().map(|f| &f.1).collect::<Vec<_>>() });
        if !self.to.owner.claude() { body["mode"]=json!(p.mode); }
        let ask = net::json(self.to.clone(), "/v1/send".into(), Some(body), 80);
        cx.spawn(async move |me, cx| {
            let r = ask.await;
            me.update(cx, |s, cx| { if let Some(p) = s.pending.iter_mut().find(|p| p.id == id) { match r { Ok(_) => p.sent = true, Err(e) => p.error = Some(e.text) } } s.settle(); cx.notify() }).ok();
        }).detach();
    }
    /// 没发出去的话，拿回输入框
    pub fn take_back(&mut self, id: &str, cx: &mut Context<Self>) { if let Some(k) = self.pending.iter().position(|p| p.id == id) { let p = self.pending.remove(k); cx.emit(Did::Back(p.text, p.files)); cx.notify() } }
    pub fn delegate(&mut self, text: String, cx: &mut Context<Self>) {
        if self.to.owner.claude() || self.submitting || self.conv.is_none() || text.trim().is_empty() { return; }
        let conv = self.conv.clone();
        self.submitting = true;
        cx.notify();
        self.act("/v1/background", Some(json!({"id": net::uuid(), "text": text, "conv": conv})), 30, cx, move |s, r, cx| {
            s.submitting = false;
            if r.is_ok() && s.conv == conv { cx.emit(Did::Delegated(text)); }
        })
    }
    pub fn current_ask(&self) -> Option<&Approval> {
        self.approval.as_ref().filter(|a| self.hidden.as_ref()!=Some(&a.id))
    }
    pub fn reduced(&self) -> bool { self.kept("ui:reduce")==Some("1") }
    pub fn activity_rows(&self) -> Vec<Value> {
        if !self.online { return Vec::new() }
        let mut rows=list(&self.activity["tasks"],Clone::clone);
        rows.retain(|r| {
            if r["kind"]=="job" && self.jobs.as_ref().is_some_and(|jobs|jobs.iter().any(|j| j.id==r["key"] && !j.active)) {return false}
            !(r["who"]==self.to.owner.who() && (r["kind"]=="blocked" || r["kind"]=="working") && r["kind"]!=self.status)
        });
        if let Some(jobs)=&self.jobs {
            for j in jobs.iter().filter(|j|j.active) {
                if !rows.iter().any(|r|r["key"]==j.id) {
                    rows.push(json!({"kind":"job","key":j.id,"title":format!("Helium · {}",j.name)}))
                }
            }
        }
        if matches!(self.status.as_str(),"working"|"blocked") && !rows.iter().any(|r|r["who"]==self.to.owner.who() && r["kind"]==self.status) {
            let verb=if self.status=="blocked" {"等你确认"} else {"正在回答"};
            rows.insert(0,json!({"kind":self.status,"who":self.to.owner.who(),"title":format!("{} {verb}",self.to.owner.name())}));
        }
        rows.sort_by_key(|row|row["kind"]!="blocked");
        rows
    }
    pub fn save_as(&mut self,f:&FileInfo,cx:&mut Context<Self>) {
        let name=f.name.replace(['/', '\\', ':'], "_");
        let dir=PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Downloads");
        let picker=cx.prompt_for_new_path(&dir,Some(&name));
        let file=f.clone();
        cx.spawn(async move |me,cx| {
            let Ok(Ok(Some(path)))=picker.await else {return};
            me.update(cx,|s,cx|s.fetch(&file,cx,move |s,result,cx| {
                let Ok(from)=result else {return s.tell("下载失败，请重试",cx)};
                cx.spawn(async move |me,cx| {
                    let written=cx.background_executor().spawn(async move {
                        let mut src=std::fs::File::open(from)?;
                        let mut dst=std::fs::OpenOptions::new().create_new(true).write(true).open(&path)?;
                        std::io::copy(&mut src,&mut dst)
                    }).await;
                    me.update(cx,|s,cx|s.tell(if written.is_ok() {"文件已保存"} else {"无法写入，请换一个未使用的文件名"},cx)).ok();
                }).detach()
            })).ok();
        }).detach()
    }
    pub fn cancel_job(&mut self, id: &str, cx: &mut Context<Self>) {
        self.act("/v1/background/stop", Some(json!({"id":id})), 30, cx, |_, _, _| ())
    }
    pub fn stop(&mut self, cx: &mut Context<Self>) { self.act("/v1/stop", Some(json!({})), 40, cx, |s, r, _| if r.is_ok() { s.halted = true }) }
    pub fn wake(&mut self, cx: &mut Context<Self>) { self.act("/v1/wake", Some(json!({})), 40, cx, |_, _, _| ()) }
    /// id 是屏幕上那一条的，免得点的时候已经换成另一件事
    pub fn decide(&mut self, id: &str, yes: bool, cx: &mut Context<Self>) {
        if self.deciding || self.approval.as_ref().is_none_or(|a| a.id != id) { return; }
        self.deciding = true; cx.notify();
        self.act("/v1/decide", Some(json!({ "id": id, "allow": yes })), 40, cx, move |s, r, _| if r.is_err() { s.deciding = false } else if !yes { s.halted = true })
    }

    // ---------- 会话 ----------
    /// 左栏的会话和待办：悄悄取，取不到就留着旧的
    pub fn take_agenda(&mut self, plans: &Value) {
        self.agenda_rev+=1;
        let today=day::local(day::now()).0;
        self.upcoming=plans.as_array().into_iter().flatten().take(3).map(|p|{
            let at=p["next"].as_f64().map(|x|{
                let (d,m)=day::local(x);
                let near=day::near(d,today);
                let when=if near.is_empty() {day::day_text(d)} else {near.into()};
                format!("{when} {:02}:{:02}",m/60,m%60)
            }).unwrap_or_else(||s(&p["rule"]));
            (at,s(if p["kind"]=="remind" {&p["text"]} else {&p["name"]}))
        }).collect();
    }
    pub fn refresh_agenda(&mut self, cx: &mut Context<Self>) {
        self.agenda_rev+=1;
        let rev=self.agenda_rev;
        let req=self.get("/v1/home".into());
        cx.spawn(async move |me,cx| {
            if let Ok(v)=req.await {
                me.update(cx, |s,cx| if s.agenda_rev==rev {s.take_agenda(&v["plans"]);cx.notify()}).ok();
            }
        }).detach();
    }
    pub fn refresh_side(&mut self, cx: &mut Context<Self>) {
        if !self.paired() { return; }
        self.refresh_past(cx);
        self.refresh_agenda(cx);
        let (a, b) = (net::json(self.to.clone(), "/v1/conversations".into(), None, 20), net::json(self.to.clone(), "/v1/todo".into(), None, 20));
        cx.spawn(async move |me, cx| {
            if let Ok(v) = a.await { me.update(cx, |s, cx| { s.talks = Some(talks(&v)); cx.notify() }).ok(); }
            match b.await {
                Ok(v) => { me.update(cx, |s, cx| { s.take_todo(&v); cx.notify() }).ok(); }
                // 旧版的 mini：只有首页那几条，勾不了
                Err(e) if e.code == 404 => { let Ok(f) = me.read_with(cx, |s, _| s.get("/v1/home".into())) else { return }; if let Ok(v) = f.await { me.update(cx, |s, cx| { s.todo = todos(&v["todo"]["items"]); s.done.clear(); cx.notify() }).ok(); } }
                _ => {}
            }
        }).detach();
    }
    /// 月历和收藏：旧版的服务端没有，就不显示
    pub fn refresh_past(&mut self, cx: &mut Context<Self>) {
        if !self.paired() { return; }
        let (a, b) = (self.get("/v1/days".into()), self.get("/v1/stars".into()));
        cx.spawn(async move |me, cx| {
            let (a, b) = (a.await, b.await);
            me.update(cx, |s, cx| {
                match a { Ok(v) => s.days = Some(list(&v["days"], |d| Some((day::split(d["day"].as_str()?).0?, d["count"].as_i64()?))).into_iter().flatten().collect()), Err(e) => if e.code == 404 { s.days = None } }
                match b { Ok(v) => s.stars = Some(list(&v["items"], |x| (self::s(&x["conv"]), x["id"].as_i64().unwrap_or(0))).into_iter().collect()), Err(e) => if e.code == 404 { s.stars = None } }
                s.beat += 1; cx.notify()
            }).ok();
        }).detach();
    }
    fn take_todo(&mut self, v: &Value) { if self.ticking > 0 { return; } self.todo = todos(&v["items"]); self.done = list(&v["done"], |x| todos(&json!([x])).remove(0)) }
    /// 勾掉或撤回一条待办：先动，没存成再变回去
    pub fn tick(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        let (from, to) = if on { (&mut self.todo, &mut self.done) } else { (&mut self.done, &mut self.todo) };
        if let Some(k) = from.iter().position(|t| t.id == id) { let t = from.remove(k); to.insert(0, t) }
        self.todo.sort_by_key(|t| t.until().unwrap_or(i64::MAX)); cx.notify();
        self.ticking += 1; // 连着勾几条时，只认最后一次的结果
        self.act("/v1/todo", Some(json!({ "id": id, "on": on })), 20, cx, |s, r, cx| { s.ticking = s.ticking.saturating_sub(1); match r { Ok(v) => s.take_todo(&v), Err(_) => s.refresh_side(cx) } })
    }
    /// 空的名字是改回自动取的
    pub fn rename(&mut self, conv: &str, name: &str, cx: &mut Context<Self>) {
        if let Some(t) = self.talks.iter_mut().flatten().find(|t| t.id == conv && !name.is_empty()) { t.title = name.into() }
        cx.notify(); self.act("/v1/rename", Some(json!({ "conv": conv, "title": name })), 20, cx, |s, _, cx| s.refresh_side(cx))
    }
    pub fn post(&self, path: &str, body: Value) -> impl Future<Output = Result<Value, Fail>> + use<> { net::json(self.to.clone(), path.into(), Some(body), 30) }
    pub fn get(&self, path: String) -> impl Future<Output = Result<Value, Fail>> + use<> { net::json(self.to.clone(), path, None, 20) }
    /// 先亮起来，没存成再变回去
    pub fn star(&mut self, spot: (String, i64), on: bool, cx: &mut Context<Self>) {
        let set = |s: &mut Self, on: bool| if let Some(l) = &mut s.stars { if on { l.insert(spot.clone()); } else { l.remove(&spot); } };
        set(self, on); cx.notify();
        let back = spot.clone();
        self.act("/v1/star", Some(json!({ "conv": spot.0, "id": spot.1, "on": on })), 20, cx, move |s, r, cx| if r.is_ok() { s.refresh_past(cx) } else if let Some(l) = &mut s.stars { if on { l.remove(&back); } else { l.insert(back); } })
    }
    /// None 是开新的一段
    pub fn open(&mut self, conv: Option<String>, cx: &mut Context<Self>) {
        if self.moving || !self.online { return; } // 换一段要几秒，别连点
        self.moving = true; cx.notify();
        self.act("/v1/open", Some(json!({ "conv": conv })), 60, cx, |s, _, _| s.moving = false)
    }

    // ---------- 她给的文件 ----------
    fn cache(&self, f: &FileInfo) -> PathBuf {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new(); (&f.path, f.mtime, f.size).hash(&mut h);
        let name = f.name.replace(['/', '\\', ':', '\0'], "_"); let name = name.trim_start_matches('.');
        self.dir.join("files").join(format!("{:016x}", h.finish())).join(if name.is_empty() { "文件" } else { name })
    }
    pub fn fetch(&mut self, f: &FileInfo, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, Result<PathBuf, String>, &mut Context<Self>) + 'static) {
        let out = self.cache(f); let ask = net::bytes(self.to.clone(), format!("/v1/file?path={}", net::quote(&f.path)), 60);
        cx.spawn(async move |me, cx| {
            let r = if out.is_file() { Ok(out) } else {
                let got = ask.await;
                cx.background_executor().spawn(async move { let b = got.map_err(|e| e.text)?; let w = || { std::fs::create_dir_all(out.parent()?).ok()?; let t = out.with_extension(format!("{}.part",net::uuid())); std::fs::write(&t, b).ok()?; std::fs::rename(&t, &out).ok() }; w().ok_or("存不下这个文件")?; Ok(out) }).await
            };
            me.update(cx, |s, cx| { done(s, r, cx); cx.notify() }).ok();
        }).detach();
    }
    pub fn picture(&mut self, f: &FileInfo, cx: &mut Context<Self>) {
        let k = format!("{}|{}", f.path, f.mtime);
        if self.pics.contains_key(&k) { return; }
        self.pics.insert(k.clone(), Pic::Wait);
        self.fetch(f, cx, move |s, r, _| { let p = r.ok().and_then(|p| std::fs::read(p).ok()).and_then(picture); s.pics.insert(k, p.map_or(Pic::Bad, |p| Pic::Got(Arc::new(p)))); });
    }
    /// 用电脑上的软件打开；不认识的类型只在访达里指给你看，免得直接运行
    pub fn open_file(&mut self, f: &FileInfo, cx: &mut Context<Self>) {
        const SAFE: [&str; 21] = ["pdf", "docx", "doc", "xlsx", "xls", "pptx", "ppt", "txt", "md", "csv", "png", "jpg", "jpeg", "gif", "webp", "heic", "mp3", "wav", "m4a", "mp4", "mov"];
        if !self.busy_file.insert(f.path.clone()) { return; }
        cx.notify(); let k = f.path.clone();
        self.fetch(f, cx, move |s, r, cx| { s.busy_file.remove(&k); match r { Ok(p) => if p.extension().and_then(|e| e.to_str()).is_some_and(|e| SAFE.contains(&e.to_lowercase().as_str())) { cx.open_with_system(&p) } else { cx.reveal_path(&p) }, Err(e) => s.tell(e, cx) } });
    }
}
pub fn picture(b: Vec<u8>) -> Option<gpui::Image> { use gpui::ImageFormat::*; let k = if b.starts_with(b"\x89PNG") { Png } else if b.starts_with(b"\xff\xd8") { Jpeg } else if b.starts_with(b"GIF8") { Gif } else if b.len() > 12 && &b[8..12] == b"WEBP" { Webp } else { return None }; Some(gpui::Image::from_bytes(k, b)) }

/// 一条回答和它后面的聊天。点卡片只是替你说一句，点过什么从聊天里就能看出来
#[derive(Clone)]
pub struct Reply { pub owner: crate::Agent, pub id: String, group: String, conv: Option<String>, item: i64 }
impl Reply {
    /// n：同一条里第几张同类的卡，改过的内容分开记
    pub fn new(owner: crate::Agent, conv: &Option<String>, item: i64, kind: &str, n: usize) -> Self { let id = format!("{}:{item}", conv.as_deref().unwrap_or("")); Reply { owner, group: format!("{id}:{kind}"), id: if n == 0 { id } else { format!("{id}#{n}") }, conv: conv.clone(), item } }
    /// 这条后面你说过的话
    pub fn after(&self, s: &Store) -> Vec<String> { let (here, old) = if self.conv == s.conv { (&s.items[..], None) } else { (&[][..], s.past.get(self.conv.as_deref().unwrap_or(""))) };
        old.into_iter().flat_map(|m| m.range(self.item + 1..).map(|x| x.1.clone())).chain(here.iter().filter(|i| i.role == "me" && i.id > self.item).map(|i| i.text.clone())).chain(s.pending.iter().filter(|p| p.conv == self.conv && p.base >= self.item).map(|p| p.text.clone())).collect() }
    pub fn said(&self, s: &Store, t: &str) -> bool { self.after(s).iter().any(|x| flat(x) == flat(t)) }
    fn claim(&self, t: &str) -> String { format!("{}:sent:{}", self.group, t.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))) }
    /// 同一条里有两张一样的卡时，这句话是不是从这一张说的
    pub fn owns(&self, s: &Store, t: &str) -> bool { let t = flat(t); s.kept(&self.claim(&t)).is_none_or(|v| v == self.id) }
    pub fn submit(&self, t: &str, cx: &mut App) { let s = self.owner.store(cx);
        // 别的会话里的卡片，点了会发到眼下这一段，所以先拦住；笔记文件里的卡片不算
        if self.conv != s.read(cx).conv && !self.conv.as_deref().is_some_and(|c| c.starts_with("file:")) { return s.update(cx, |s, cx| s.tell("这张卡在另一段会话里，回到那一段再点", cx)); }
        let k = self.claim(&flat(t)); s.update(cx, |s, cx| { s.keep(&k, Some(self.id.clone()), cx); s.send(t, cx) }) }
}
/// 每一行有没有勾；改过的记成“1名字”，她重写卡片时名字没变的还记得
pub fn ticked(rows: &[Vec<String>], saved: Option<&str>) -> Vec<bool> { let m: HashMap<&str, bool> = saved.map_or(HashMap::new(), |t| t.lines().filter(|l| l.len() > 1 && l.is_char_boundary(1)).map(|l| (&l[1..], l.starts_with('1'))).collect()); rows.iter().map(|r| m.get(r[0].as_str()).copied().unwrap_or(r[2] == "x")).collect() }
pub fn ticks_text(rows: &[Vec<String>], on: &[bool]) -> String { rows.iter().zip(on).map(|(r, y)| format!("{}{}", *y as u8, r[0])).collect::<Vec<_>>().join("\n") }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moods() {
        let mut t = Times::default();
        t.next("idle", 10_000., 9_990.); assert_eq!(t.mood(10_000.), "done"); assert_eq!(t.mood(10_100.), "idle"); assert_eq!(t.mood(11_000.), "sleeping");
        t.next("working", 12_000., 0.); assert_eq!((t.mood(12_000.5), t.mood(12_010.), t.mood(12_040.)), ("received", "working", "busy"));
        t.next("blocked", 12_050., 0.); assert_eq!(t.mood(12_100.), "received");
        t.next("working", 12_110., 0.); assert_eq!(t.mood(12_111.), "busy");
        t.next("idle", 12_120., 0.); assert_eq!(t.mood(12_130.), "done");
        t.next("off", 12_200., 0.); assert_eq!(t.mood(12_201.), "sleeping");
    }
    #[test]
    fn sorts_todos() {
        let l = todos(&json!([{"id": "a", "text": "没写的", "due": "没写", "day": "2026-12-20"}, {"id": "b", "text": "晚的", "due": "周三 14:00", "from": "群，老师，2026-12-25 10:00", "day": "2026-12-26"}, {"id": "c", "text": "急的", "due": "今晚", "from": "群，老师，2026-12-25 10:00", "day": "2026-12-26"}]));
        assert_eq!(l.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["c", "b", "a"]);
        assert_eq!((l[0].until(), l[2].until(), l[2].due.as_str()), (Some(day::days(2026, 12, 25)), None, "")); // 从发消息那天算
        assert!(todos(&json!([{"text": "旧版的", "due": "今晚"}]))[0].until().is_none() && todos(&Value::Null).is_empty());
        assert_eq!(said(&json!({"items": [{"conv": "a", "id": 3, "role": "her", "day": "2026-12-25", "cut": "x"}]}))[0].day, day::days(2026, 12, 25));
    }
    #[test]
    fn merges() { let i = |id| Item { id, ..Default::default() }; let ids = |l: Vec<Item>| l.iter().map(|i| i.id).collect::<Vec<_>>(); assert_eq!(ids(merge(vec![i(1), i(2), i(3)], 2, vec![i(2), i(4)])), [1, 2, 4]); assert_eq!(ids(merge(vec![i(1)], 0, vec![i(7)])), [7]); }
    #[test]
    fn remembers_ticks() { let r = vec![vec!["甲".to_string(), String::new(), "x".into()], vec!["乙".into(), String::new(), String::new()]]; assert_eq!(ticked(&r, None), [true, false]); assert_eq!(ticked(&r, Some(&ticks_text(&r, &[false, true]))), [false, true]); assert_eq!(ticked(&r, Some("1乙\n坏")), [true, true]); }
    #[test]
    fn peer_only_from_receipt() {
        let v = json!({"id":5,"role":"her","text":"原回答","peer":{"source":"Claude","ref":"ab".repeat(32),"count":2,"at":1798295315.0}});
        assert!(item(crate::Agent::Claude, &v).peer.is_none());
        assert!(item(crate::Agent::Kimi, &v).peer.unwrap().label.contains("Claude 的 2 段对话"));
        assert!(item(crate::Agent::Kimi, &json!({"text":"原回答","peer":{"ref":"../test"}})).peer.is_none());
    }
    #[test]
    fn reads_items() { let i = item(crate::Agent::Kimi, &json!({"id": 3, "role": "her", "text": "好", "steps": null, "files": [{"name": "a.pdf", "path": "x/a.pdf", "size": null, "mtime": 1.5}], "at": 1.0})); assert_eq!((i.id, i.files[0].size, i.files[0].mtime), (3, None, 1)); assert_eq!(item(crate::Agent::Kimi, &Value::Null).id, 0); assert!(approval(&Value::Null).is_none()); }
}
