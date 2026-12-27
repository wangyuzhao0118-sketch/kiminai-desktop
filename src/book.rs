//! 右边的三页：她做好的文件、日程、记忆。各自取数据，左栏每刷新一次跟着更新。
use crate::{chat::Page, day, input::{Changed, Enter, Input, Sent}, net::Fail, store::{FileInfo, file, list, s}, theme::theme, ui::{self, Icon, icon}, work::{Kind, Tab}};
use gpui::{prelude::*, *};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn quiet(s: impl Into<SharedString>, cx: &App) -> Div { div().w_full().py(px(40.)).px(px(30.)).text_center().text_size(px(14.5)).text_color(theme(cx).soft).child(s.into()) }
fn title(s: impl Into<SharedString>, cx: &App) -> Div { div().px(px(4.)).pt(px(14.)).pb(px(2.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(theme(cx).soft).child(s.into()) }
/// 中间那一栏，太宽时居中
fn page(id: &'static str) -> Stateful<Div> { div().id(id).size_full().overflow_y_scroll().px(px(24.)).pt(px(16.)).pb(px(30.)) }
fn body() -> Div { div().w_full().max_w(px(720.)).mx_auto().flex().flex_col().gap(px(10.)) }
/// 12月27日（周日）08:00 / 今天 08:00
fn when(at: f64) -> String { let (d, m) = day::local(at); let n = day::near(d, day::local(day::now()).0); format!("{} {:02}:{:02}", if n.is_empty() { day::day_text(d) } else { n.into() }, m / 60, m % 60) }

impl Page {
    fn book(&mut self, key: &'static str, name: &'static str, i: Icon, cx: &mut Context<Self>, make: impl FnOnce(&mut Context<Self>) -> (AnyView, Option<ListState>)) {
        self.tray.pick = None; self.unlight(cx);
        if !self.work.go(key) { let (v, l) = make(cx); self.work.put(Tab { key: key.into(), name: name.into(), kind: Kind::Book(v, i, l), file: None }) }
        cx.notify()
    }
    pub fn show_files(&mut self, cx: &mut Context<Self>) { let me = cx.weak_entity(); let owner = self.owner; self.book("files", "文件", Icon::Box, cx, |cx| { let v = cx.new(|cx| Files::new(owner, me, cx)); let l = v.read(cx).list.clone(); (v.into(), Some(l)) }) }
    pub fn show_memory(&mut self, cx: &mut Context<Self>) { let owner = self.owner; self.book("memory", "记忆", Icon::Book, cx, |cx| (cx.new(|cx| Memory::new(owner, cx)).into(), None)) }
    /// text 有值就直接打开“加一条”，把这句话填好
    pub fn show_plans(&mut self, text: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let owner = self.owner; self.book("plans", "日程", Icon::Bell, cx, |cx| (cx.new(|cx| Plans::new(owner, cx)).into(), None));
        let Some(text) = text else { return };
        if let Some(Kind::Book(v, ..)) = self.work.tabs.get(self.work.at).map(|t| &t.kind) && let Ok(p) = v.clone().downcast::<Plans>() { p.update(cx, |p, cx| p.begin(&text, window, cx)) }
    }
}
/// 左栏刷新了就重取一次
fn follow<T: 'static>(owner: crate::Agent, cx: &mut Context<T>, load: fn(&mut T, &mut Context<T>)) -> Subscription {
    let st = owner.store(cx); let mut beat = st.read(cx).beat;
    cx.observe(&st, move |me, st, cx| { let b = st.read(cx).beat; if b != beat { beat = b; load(me, cx) } })
}
fn tell(owner: crate::Agent, t: impl Into<String>, cx: &mut App) { let t = t.into(); owner.store(cx).update(cx, |s, cx| s.tell(t, cx)) }

// ---------- 文件 ----------
#[derive(Clone, Copy, PartialEq)]
enum Sort { All, Doc, Pic, Other }
fn sort(f: &FileInfo) -> Sort { if f.image { return Sort::Pic; } match f.name.rsplit_once('.').map_or("", |x| x.1).to_lowercase().as_str() { "pdf" | "md" | "markdown" | "doc" | "docx" | "ppt" | "pptx" | "xls" | "xlsx" | "csv" | "txt" | "tex" => Sort::Doc, "heic" | "svg" | "bmp" | "tiff" => Sort::Pic, _ => Sort::Other } }
/// 留下哪几个，按天分开；Err 是日期那一行
fn shelf(all: &[(FileInfo, f64)], kind: Sort, q: &str, today: i64) -> Vec<Result<(FileInfo, f64), String>> {
    let (q, mut last, mut out) = (q.trim().to_lowercase(), None, vec![]);
    for (f, at) in all.iter().filter(|(f, _)| (kind == Sort::All || sort(f) == kind) && q.split_whitespace().all(|k| f.name.to_lowercase().contains(k))) {
        let d = day::local(*at).0;
        if last != Some(d) { last = Some(d); let n = day::near(d, today); out.push(Err(if n.is_empty() { day::day_text(d) } else { n.into() })) }
        out.push(Ok((f.clone(), *at)))
    }
    out
}
pub struct Files { owner: crate::Agent, page: WeakEntity<Page>, input: Entity<Input>, kind: Sort, all: Option<Vec<(FileInfo, f64)>>, rows: Vec<Result<(FileInfo, f64), String>>, bad: String, list: ListState, _subs: Vec<Subscription> }
impl Files {
    fn new(owner: crate::Agent, page: WeakEntity<Page>, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| Input::new("按名字找", "按名字找文件", Enter::Next, cx));
        let subs = vec![cx.subscribe(&input, |f: &mut Self, _, _: &Changed, cx| f.sift(cx)), follow(owner, cx, Self::load)];
        let mut me = Files { owner, page, input, kind: Sort::All, all: None, rows: vec![], bad: String::new(), list: ListState::new(0, ListAlignment::Top, px(400.)), _subs: subs };
        me.load(cx); me
    }
    fn load(&mut self, cx: &mut Context<Self>) {
        let ask = self.owner.store(cx).read(cx).get("/v1/files".into());
        cx.spawn(async move |me, cx| { let r = ask.await; me.update(cx, |f, cx| { match r { Ok(v) => { let l = list(&v["items"], |x| (file(x), x["at"].as_f64().unwrap_or(0.))); if f.all.as_ref() != Some(&l) { f.all = Some(l); f.sift(cx) } } Err(e) => f.bad = e.text } cx.notify() }).ok(); }).detach()
    }
    fn sift(&mut self, cx: &mut Context<Self>) {
        let q = self.input.read(cx).e.text.clone();
        self.rows = shelf(self.all.as_deref().unwrap_or(&[]), self.kind, &q, day::local(day::now()).0);
        self.list.reset(self.rows.len()); cx.notify()
    }
    fn row(&mut self, k: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let wrap = |d: AnyElement| div().w_full().px(px(24.)).pb(px(if k + 1 == self.rows.len() { 24. } else { 0. })).child(div().w_full().max_w(px(720.)).mx_auto().child(d)).into_any_element();
        match self.rows.get(k) {
            Some(Err(d)) => wrap(title(d.clone(), cx).pb(px(6.)).into_any_element()),
            Some(Ok((f, at))) => {
                let (g, h, m) = (f.clone(), f.clone(), day::local(*at).1);
                let busy = self.owner.store(cx).read(cx).busy_file.contains(&f.path);
                wrap(div().id(k).group("file").relative().w_full().h(px(52.)).px(px(10.)).rounded(px(12.)).cursor_pointer().hover(move |s| s.bg(t.accent.opacity(0.06))).flex().items_center().gap(px(12.))
                    .child(ui::under("open", format!("打开 {}", f.name)).on_click(cx.listener(move |me, _, _, cx| { me.page.update(cx, |p, cx| p.show_file(&g, cx)).ok(); })))
                    .child(div().flex_none().size(px(34.)).rounded(px(10.)).bg(t.mine).flex().items_center().justify_center().child(icon(if sort(f) == Sort::Pic { Icon::Pic } else { Icon::Page }, 18., t.accent)))
                    .child(div().flex_1().min_w_0().flex().flex_col().child(div().truncate().text_size(px(14.5)).child(f.name.clone())).child(div().text_size(px(12.)).text_color(t.soft).child(format!("{:02}:{:02}　{}", m / 60, m % 60, if busy { "正在取…".into() } else { crate::tray::size_text(f.size.unwrap_or(0)) }))))
                    .child(ui::word("out", "用其他软件打开", t.accent).text_size(px(13.)).occlude().opacity(0.).group_hover("file", |s| s.opacity(1.)).on_click(cx.listener(move |f, _, _, cx| { cx.stop_propagation(); let h = h.clone(); f.owner.store(cx).update(cx, |s, cx| s.open_file(&h, cx)) }))).into_any_element())
            }
            None => div().into_any_element(),
        }
    }
}
impl Render for Files {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chip = |id: &'static str, n: &'static str, k: Sort, cx: &mut Context<Self>| ui::chip(id, n, self.kind == k, cx).on_click(cx.listener(move |f, _, _, cx| { f.kind = k; f.sift(cx) }));
        let chips = [chip("a", "全部", Sort::All, cx), chip("d", "文档", Sort::Doc, cx), chip("p", "图片", Sort::Pic, cx), chip("o", "其他", Sort::Other, cx)];
        let empty = match &self.all { None if self.bad.is_empty() => Some("正在取…".to_string()), None => Some(self.bad.clone()), Some(l) if l.is_empty() => Some("她还没有做过文件".into()), _ if self.rows.is_empty() => Some("没有这样的文件".into()), _ => None };
        div().size_full().flex().flex_col()
            .child(div().flex_none().w_full().px(px(24.)).pt(px(14.)).pb(px(8.)).child(div().w_full().max_w(px(720.)).mx_auto().flex().flex_wrap().items_center().gap(px(8.)).child(div().flex_1().min_w(px(150.)).child(ui::field(&self.input, window, cx))).child(div().flex().gap(px(6.)).children(chips))))
            .child(div().flex_1().min_h_0().w_full().map(|d| match empty { Some(e) => d.child(quiet(e, cx)), None => d.child(list_view(self.list.clone(), cx)) }))
    }
}
fn list_view(l: ListState, cx: &mut Context<Files>) -> impl IntoElement + use<> { gpui::list(l, cx.processor(|f, k, _, cx| f.row(k, cx))).size_full() }

// ---------- 日程 ----------
#[derive(Clone, Debug, PartialEq)]
struct Plan { id: String, remind: bool, name: String, text: String, rule: String, paused: bool, once: bool, next: f64, gone: String, last: Option<(f64, String, bool)> }
fn plan(v: &Value) -> Plan { let l = &v["last"]; Plan { id: s(&v["id"]), remind: v["kind"] == "remind", name: s(&v["name"]), text: s(&v["text"]), rule: s(&v["rule"]), paused: v["paused"] == true, once: v["repeat"] == "once", next: v["next"].as_f64().unwrap_or(0.), gone: s(&v["gone"]), last: l.is_object().then(|| (l["at"].as_f64().unwrap_or(0.), s(&l["text"]), l["ok"] != false)) } }
struct All { items: Vec<Plan>, done: Vec<Plan>, auto: Vec<(String, String, String, bool)>, quota: Vec<(String, i64)> }
fn all(v: &Value) -> All { All { items: list(&v["items"], plan), done: list(&v["done"], plan), auto: list(&v["auto"], |a| (s(&a["name"]), s(&a["rule"]), s(&a["state"]), a["ok"] != false)), quota: list(&v["quota"], |q| (s(&q["name"]), q["left"].as_i64().unwrap_or(0))) } }
/// 正在加的那一条
struct Form { remind: bool, rep: usize, day: i64, days: BTreeSet<u8> }
pub struct Plans { scroll: ScrollHandle, owner: crate::Agent, all: Option<All>, bad: String, busy: bool, open: Option<String>, form: Option<Form>, text: Entity<Input>, time: Entity<Input>, _subs: Vec<Subscription> }
impl Plans {
    fn new(owner: crate::Agent, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| Input::new("提醒什么", "内容", Enter::Line, cx));
        let time = cx.new(|cx| Input::new("20:00", "几点", Enter::Next, cx));
        let subs = vec![cx.subscribe(&text, |_: &mut Self, _, _: &Changed, cx| cx.notify()), cx.subscribe(&time, |_: &mut Self, _, _: &Changed, cx| cx.notify()), cx.subscribe(&time, |p: &mut Self, _, _: &Sent, cx| p.save(cx)), follow(owner, cx, Self::load)];
        let mut me = Plans { scroll: Default::default(), owner, all: None, bad: String::new(), busy: false, open: None, form: None, text, time, _subs: subs };
        me.load(cx); me
    }
    fn load(&mut self, cx: &mut Context<Self>) { let ask = self.owner.store(cx).read(cx).get("/v1/tasks".into()); cx.spawn(async move |me, cx| { let r = ask.await; me.update(cx, |p, cx| { if !p.busy { match r { Ok(v) => p.all = Some(all(&v)), Err(e) => p.bad = e.text } } cx.notify() }).ok(); }).detach() }
    fn change(&mut self, q: Value, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, &mut Context<Self>) + 'static) {
        if self.busy { return; }
        self.busy = true; cx.notify();
        let ask = self.owner.store(cx).read(cx).post("/v1/tasks", q);
        cx.spawn(async move |me, cx| { let r = ask.await; me.update(cx, |p, cx| { p.busy = false; match r { Ok(v) => { p.all = Some(all(&v)); p.owner.store(cx).update(cx,|s,cx|s.refresh_agenda(cx)); done(p, cx) } Err(Fail { code, text }) => { tell(p.owner, text, cx); if code == 409 { p.load(cx) } } } cx.notify() }).ok(); }).detach()
    }
    pub fn begin(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (d, m) = day::local(day::now() + 3600.); let m = if m < 7 * 60 { 9 * 60 } else { m }; // 半夜打开就先写早上 9 点
        self.text.update(cx, |i, cx| i.set(text, cx)); self.time.update(cx, |i, cx| i.set(&format!("{:02}:00", m / 60), cx));
        self.form = Some(Form { remind: true, rep: 0, day: d, days: [1].into() });
        window.focus(&if text.is_empty() { self.text.focus_handle(cx) } else { self.time.focus_handle(cx) }, cx); cx.notify()
    }
    /// 填好了没有；没有就说缺什么
    fn ready(&self, cx: &App) -> Result<Value, &'static str> {
        let Some(f) = &self.form else { return Err("") };
        let text = self.text.read(cx).e.text.trim().to_string();
        if text.is_empty() { return Err(if f.remind { "写上提醒什么" } else { "写上要做什么" }); }
        let Some(clock) = day::moment(&self.time.read(cx).e.text).filter(|c| c.len() == 5) else { return Err("时间写成 20:00 这样") };
        let now = day::local(day::now());
        if f.rep == 0 && (f.day, day::split(&clock).1.unwrap_or(0)) <= now { return Err("这个时间已经过了") }
        let (rep, days) = (["once", "daily", "weekly", "weekly"][f.rep], if f.rep == 2 { "1,2,3,4,5".to_string() } else { f.days.iter().map(u8::to_string).collect::<Vec<_>>().join(",") });
        Ok(json!({ "op": "add", "kind": if f.remind { "remind" } else { "do" }, "text": text, "time": clock, "repeat": rep, "date": day::join(Some(f.day), None), "days": days }))
    }
    fn save(&mut self, cx: &mut Context<Self>) { match self.ready(cx) { Ok(q) => self.change(q, cx, |p, cx| { p.form = None; tell(p.owner, "加好了", cx) }), Err(e) => if !e.is_empty() { tell(self.owner, e, cx) } } }
    fn form(&self, f: &Form, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = theme(cx);
        let set = |id: SharedString, n: String, on: bool, cx: &mut Context<Self>, to: fn(&mut Form, i64), v: i64| ui::chip(id, n, on, cx).on_click(cx.listener(move |p, _, _, cx| { if let Some(f) = &mut p.form { to(f, v) } cx.notify() }));
        let row = || div().w_full().flex().flex_wrap().items_center().gap(px(6.));
        let today = day::local(day::now()).0;
        let ready = self.ready(cx);
        let ok = ready.is_ok() && !self.busy;
        ui::sheet(cx).max_w_full().p(px(16.)).flex().flex_col().gap(px(12.))
            .child(row().child(set("me".into(), "提醒我".into(), f.remind, cx, |f, _| f.remind = true, 0)).child(set("do".into(), "让她去做".into(), !f.remind, cx, |f, _| f.remind = false, 0)))
            .child(ui::field(&self.text, window, cx))
            .child(row().children(["一次", "每天", "工作日", "每周"].into_iter().enumerate().map(|(i, n)| set(format!("r{i}").into(), n.into(), f.rep == i, cx, |f, v| f.rep = v as usize, i as i64))))
            .when(f.rep == 0, |d| d.child(row().children((0..3).map(|i| set(format!("d{i}").into(), day::near(today + i, today).into(), f.day == today + i, cx, |f, v| f.day = v, today + i)))
                .child(div().h(px(32.)).rounded(px(10.)).border_1().border_color(if f.day > today + 2 { t.accent } else { t.line }).when(f.day > today + 2, |d| d.bg(t.tint())).flex().items_center()
                    .child(ui::round("back", "前一天", Icon::Left, cx).size(px(30.)).when(f.day <= today, |d| d.opacity(0.3)).on_click(cx.listener(move |p, _, _, cx| { if let Some(f) = &mut p.form { f.day = (f.day - 1).max(today) } cx.notify() })))
                    .child(div().min_w(px(112.)).text_center().text_size(px(13.5)).child(day::day_text(f.day)))
                    .child(ui::round("on", "后一天", Icon::Right, cx).size(px(30.)).on_click(cx.listener(|p, _, _, cx| { if let Some(f) = &mut p.form { f.day += 1 } cx.notify() }))))))
            .when(f.rep == 3, |d| d.child(row().children("一二三四五六日".chars().enumerate().map(|(i, c)| set(format!("w{i}").into(), c.to_string(), f.days.contains(&(i as u8 + 1)), cx, |f, v| { let v = v as u8; if !f.days.remove(&v) { f.days.insert(v); } else if f.days.is_empty() { f.days.insert(v); } }, i as i64 + 1)))))
            .child(row().child(div().text_size(px(14.)).text_color(t.soft).child("几点")).child(div().w(px(92.)).child(ui::field(&self.time, window, cx)))
                .child(div().flex_1().min_w(px(120.)).text_size(px(13.)).text_color(t.soft).child(match ready { Err(e) => e, _ if f.remind => "到点在手机上响，不用额度", _ => "每次会用一点额度；要发送、删除时还是先问你" }))
                .child(ui::word("no", "取消", t.soft).on_click(cx.listener(|p, _, _, cx| { p.form = None; cx.notify() })))
                .child(ui::button("save", if self.busy { "正在保存…" } else { "保存" }, true, ok, cx).h(px(36.)).rounded(px(11.)).text_size(px(14.)).when(ok, |b| b.on_click(cx.listener(|p, _, _, cx| p.save(cx))))))
    }
}
impl Render for Plans {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let hint = if self.form.as_ref().is_some_and(|f| !f.remind) { "写清楚做什么、结果怎么给" } else { "提醒什么" };
        self.text.update(cx, |i, _| i.hint(hint));
        let mut b = body();
        b = match &self.form { Some(f) => b.child(self.form(f, window, cx)), None => b.child(div().w_full().flex().items_center().child(div().flex_1().min_w_0().text_size(px(13.5)).text_color(t.soft).child("也可以直接和她说，比如“明早 8 点提醒我交作业”。")).child(ui::word("add", "加一条", t.accent).on_click(cx.listener(|p, _, window, cx| p.begin("", window, cx))))) };
        let Some(v) = &self.all else { return page("plans").track_scroll(&self.scroll).child(b.child(quiet(if self.bad.is_empty() { "正在取…".to_string() } else { self.bad.clone() }, cx))) };
        if v.items.is_empty() { b = b.child(quiet("还没有安排", cx)) }
        for x in &v.items {
            let open = self.open.as_ref() == Some(&x.id);
            let (id, k) = (x.id.clone(), if x.remind { Icon::Bell } else { Icon::Clock });
            let say = if x.paused { format!("{}，已停用", x.rule) } else if x.once { when(x.next) } else { format!("{}，下次{}", x.rule, when(x.next)) };
            let act = |k: &'static str, n: &'static str, op: &'static str, c: Hsla, note: &'static str, cx: &mut Context<Self>| { let id = x.id.clone(); ui::word(k, n, c).text_size(px(13.5)).occlude().on_click(cx.listener(move |p, _, _, cx| { cx.stop_propagation(); p.change(json!({ "op": op, "id": id }), cx, move |p, cx| if !note.is_empty() { tell(p.owner, note, cx) }) })) };
            b = b.child(ui::sheet(cx).max_w_full().id(SharedString::from(x.id.clone())).relative().px(px(14.)).py(px(12.)).cursor_pointer().hover(move |s| s.border_color(t.edge)).flex().gap(px(12.))
                .child(ui::under("open", format!("{}，{say}", x.name)).aria_expanded(open).on_click(cx.listener(move |p, _, _, cx| { p.open = if open { None } else { Some(id.clone()) }; cx.notify() })))
                .child(div().flex_none().pt(px(2.)).child(icon(k, 20., if x.paused { t.soft } else { t.accent })))
                .child(div().flex_1().min_w_0().flex().flex_col().gap(px(3.)).child(div().w_full().line_clamp(2).when(x.paused, |d| d.text_color(t.soft)).child(x.name.clone())).child(div().text_size(px(13.)).text_color(t.soft).child(say))
                    .when(open && x.text != x.name, |d| d.child(div().pt(px(4.)).text_size(px(14.)).line_height(px(22.)).child(x.text.clone())))
                    .when_some(x.last.as_ref().filter(|_| !x.remind), |d, (at, s, ok)| d.child(div().text_size(px(13.)).line_height(px(20.)).text_color(if *ok { t.soft } else { t.amber }).when(!open, |d| d.line_clamp(1)).child(format!("{}：{}", when(*at), if s.is_empty() { "做完了" } else { s }))))
                    .when(open, |d| d.child(div().ml(px(-8.)).pt(px(4.)).flex().when(self.busy, |d| d.opacity(0.5))
                        .when(!x.remind, |d| d.child(act("run", "马上做一次", "run", t.accent, "好，她有空就做", cx)))
                        .child(if x.paused { act("on", "启用", "resume", t.accent, "", cx) } else { act("off", "停用", "pause", t.accent, "", cx) })
                        .child(act("del", "删除", "delete", t.red, "已删除，在下面“以前的”里能恢复", cx))))));
        }
        if !v.auto.is_empty() { b = b.child(title("她自动做的", cx)).child(ui::sheet(cx).max_w_full().px(px(16.)).py(px(12.)).flex().flex_col().gap(px(11.)).children(v.auto.iter().map(|(n, r, st, ok)| div().w_full().flex().gap(px(12.)).child(div().flex_1().min_w_0().flex().flex_col().child(div().text_size(px(14.5)).child(n.clone())).child(div().text_size(px(12.5)).text_color(t.soft).child(r.clone()))).child(div().flex_1().min_w_0().text_right().text_size(px(13.)).line_height(px(20.)).text_color(if *ok { t.soft } else { t.amber }).child(st.clone()))))) }
        if !v.done.is_empty() { b = b.child(title("以前的", cx)).children(v.done.iter().map(|x| { let (id, cut) = (x.id.clone(), x.gone == "删除");
            div().w_full().px(px(4.)).flex().items_center().text_size(px(14.)).text_color(t.soft).child(div().flex_1().min_w_0().child(div().truncate().child(x.name.clone())).child(div().text_size(px(12.5)).child(format!("{}，{}", x.rule, if cut { "已删除" } else { "做过了" }))))
                .when(cut, |d| d.child(ui::word(SharedString::from(format!("b{id}")), "恢复", t.accent).on_click(cx.listener(move |p, _, _, cx| p.change(json!({ "op": "restore", "id": id }), cx, |_, _| ()))))) })) }
        if !v.quota.is_empty() { b = b.child(div().px(px(4.)).pt(px(10.)).text_size(px(12.5)).line_height(px(19.)).text_color(t.soft).child(format!("AGY 额度：{}。提醒不用额度，定时任务每做一次用一点。", v.quota.iter().map(|(n, k)| format!("{n}还剩 {k}%")).collect::<Vec<_>>().join("，")))) }
        page("plans").track_scroll(&self.scroll).child(b)
    }
}

// ---------- 记忆 ----------
#[derive(Clone, Debug, Default, PartialEq)]
struct Memo { id: String, cat: String, text: String, date: String, pinned: bool }
struct Kept { cats: Vec<String>, items: Vec<Memo>, diary: Vec<(String, Vec<String>)>, today: Vec<String>, undo: bool }
fn kept(v: &Value) -> Kept { Kept { cats: list(&v["cats"], s), items: list(&v["items"], |m| Memo { id: s(&m["id"]), cat: s(&m["cat"]), text: s(&m["text"]), date: s(&m["date"]), pinned: m["pinned"] == true }), diary: list(&v["diary"], |d| (s(&d["title"]), list(&d["items"], s))), today: list(&v["today"], |l| s(l).trim_start_matches("- ").to_string()), undo: v["undo"] == true } }
fn hint(c: &str) -> &'static str { match c { "偏好" => "你喜欢怎样", "决定" => "你定下的事", "项目" => "正在做的事", "未完成" => "还没做完的", _ => "" } }
const MOST: usize = 120;
pub struct Memory { scroll: ScrollHandle, owner: crate::Agent, all: Option<Kept>, bad: String, busy: bool, log: bool, sure: bool, edit: Option<Memo>, text: Entity<Input>, _subs: Vec<Subscription> }
impl Memory {
    fn new(owner: crate::Agent, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| Input::new("一句话，不写密码和账号", "内容", Enter::Next, cx));
        let subs = vec![cx.subscribe(&text, |_: &mut Self, _, _: &Changed, cx| cx.notify()), cx.subscribe(&text, |m: &mut Self, _, _: &Sent, cx| m.save(cx)), follow(owner, cx, Self::load)];
        let mut me = Memory { scroll: Default::default(), owner, all: None, bad: String::new(), busy: false, log: false, sure: false, edit: None, text, _subs: subs };
        me.load(cx); me
    }
    fn load(&mut self, cx: &mut Context<Self>) { let ask = self.owner.store(cx).read(cx).get("/v1/memory".into()); cx.spawn(async move |me, cx| { let r = ask.await; me.update(cx, |m, cx| { if !m.busy { match r { Ok(v) => m.all = Some(kept(&v)), Err(e) => m.bad = e.text } } cx.notify() }).ok(); }).detach() }
    fn change(&mut self, q: Value, note: &'static str, cx: &mut Context<Self>) {
        if self.busy { return; }
        self.busy = true; self.sure = false; cx.notify();
        let ask = self.owner.store(cx).read(cx).post("/v1/memory", q);
        cx.spawn(async move |me, cx| { let r = ask.await; me.update(cx, |m, cx| { m.busy = false; match r { Ok(v) => { m.all = Some(kept(&v)); m.edit = None; if !note.is_empty() { tell(m.owner, note, cx) } } Err(e) => { tell(m.owner, e.text, cx); if e.code == 409 { m.load(cx) } } } cx.notify() }).ok(); }).detach()
    }
    fn begin(&mut self, m: Memo, window: &mut Window, cx: &mut Context<Self>) { self.text.update(cx, |i, cx| i.set(&m.text, cx)); self.edit = Some(m); window.focus(&self.text.focus_handle(cx), cx); cx.notify() }
    fn ready(&self, cx: &App) -> bool {
        let Some(e) = &self.edit else { return false };
        let (t, n) = { let t = self.text.read(cx).e.text.trim().to_string(); let n = t.chars().count(); (t, n) };
        let was = self.all.as_ref().and_then(|a| a.items.iter().find(|x| x.id == e.id));
        !self.busy && (2..=MOST).contains(&n) && was.is_none_or(|w| w.text != t || w.cat != e.cat)
    }
    fn save(&mut self, cx: &mut Context<Self>) { if !self.ready(cx) { return; } let Some(e) = self.edit.clone() else { return }; let t = self.text.read(cx).e.text.trim().to_string(); self.change(json!({ "op": if e.id.is_empty() { "add" } else { "edit" }, "id": e.id, "text": t, "cat": e.cat }), if e.id.is_empty() { "记下了" } else { "改好了" }, cx) }
    fn editor(&self, e: &Memo, cats: &[String], window: &Window, cx: &mut Context<Self>) -> Div {
        let t = theme(cx);
        let ok = self.ready(cx);
        let n = self.text.read(cx).e.text.trim().chars().count();
        let act = |k: &'static str, name: &'static str, op: &'static str, c: Hsla, note: &'static str, cx: &mut Context<Self>| { let id = e.id.clone(); ui::word(k, name, c).on_click(cx.listener(move |m, _, _, cx| m.change(json!({ "op": op, "id": id }), note, cx))) };
        div().w_full().py(px(12.)).flex().flex_col().gap(px(10.))
            .child(ui::field(&self.text, window, cx))
            .child(div().w_full().flex().flex_wrap().gap(px(6.)).children(cats.iter().map(|c| { let k = c.clone(); ui::chip(SharedString::from(c.clone()), c.clone(), *c == e.cat, cx).on_click(cx.listener(move |m, _, _, cx| { if let Some(e) = &mut m.edit { e.cat = k.clone() } cx.notify() })) })))
            .child(div().w_full().ml(px(-8.)).flex().items_center()
                .when(!e.id.is_empty(), |d| d.child(if e.pinned { act("pin", "取消固定", "unpin", t.accent, "", cx) } else { act("pin", "固定", "pin", t.accent, "固定了，她整理时不会改也不会删", cx) }).child(act("del", "删除", "delete", t.red, "已删除，在“整理记录”里能撤销", cx)))
                .child(div().flex_1().px(px(8.)).text_right().text_size(px(12.5)).text_color(t.red).when(n > MOST, |d| d.child(format!("最多 {MOST} 个字，现在 {n} 个"))))
                .child(ui::word("no", "取消", t.soft).on_click(cx.listener(|m, _, _, cx| { m.edit = None; cx.notify() })))
                .child(ui::button("save", if self.busy { "正在保存…" } else { "保存" }, true, ok, cx).h(px(36.)).rounded(px(11.)).text_size(px(14.)).when(ok, |b| b.on_click(cx.listener(|m, _, _, cx| m.save(cx))))))
    }
}
impl Render for Memory {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let log = self.log;
        let mut b = body().child(div().w_full().flex().items_center().gap(px(6.))
            .child(ui::chip("kept", "记着的", !log, cx).on_click(cx.listener(|m, _, _, cx| { m.log = false; cx.notify() }))).child(ui::chip("log", "整理记录", log, cx).on_click(cx.listener(|m, _, _, cx| { m.log = true; m.sure = false; cx.notify() })))
            .child(div().flex_1()).when(!log, |d| d.child(ui::word("add", "记一条", t.accent).on_click(cx.listener(|m, _, window, cx| m.begin(Memo { cat: "偏好".into(), ..Default::default() }, window, cx))))));
        let Some(v) = &self.all else { return page("memory").track_scroll(&self.scroll).child(b.child(quiet(if self.bad.is_empty() { "正在取…".to_string() } else { self.bad.clone() }, cx))) };
        let card = move || div().w_full().rounded(px(18.)).bg(t.card).border_1().border_color(t.line).px(px(16.)).py(px(12.)).flex().flex_col();
        if !log {
            if let Some(e) = self.edit.as_ref().filter(|e| e.id.is_empty()) { b = b.child(card().py(px(4.)).child(self.editor(e, &v.cats, window, cx))) }
            if v.items.is_empty() { b = b.child(quiet("还没有长期记忆。空闲 2 小时后她会自己整理，你也可以先记一条。", cx)) }
            for c in &v.cats {
                let mut l: Vec<&Memo> = v.items.iter().filter(|m| m.cat == *c).collect();
                if l.is_empty() { continue; }
                l.sort_by_key(|m| !m.pinned);
                let n = l.len();
                b = b.child(card().child(div().w_full().pb(px(8.)).flex().items_baseline().gap(px(9.)).child(div().font_weight(FontWeight::SEMIBOLD).child(c.clone())).child(div().flex_1().text_size(px(12.5)).text_color(t.soft).child(hint(c))).child(div().text_size(px(13.)).text_color(t.soft).child(n.to_string())))
                    .children(l.into_iter().map(|m| { let line = div().w_full().border_t_1().border_color(t.line);
                        if let Some(e) = self.edit.as_ref().filter(|e| e.id == m.id) { return line.child(self.editor(e, &v.cats, window, cx)).into_any_element(); }
                        let m2 = m.clone();
                        line.child(div().id(SharedString::from(m.id.clone())).group("memo").role(Role::Button).aria_label(format!("修改：{}", m.text)).w_full().mx(px(-8.)).px(px(8.)).py(px(9.)).rounded(px(9.)).cursor_pointer().hover(move |s| s.bg(t.accent.opacity(0.05))).flex().gap(px(10.)).on_click(cx.listener(move |me, _, window, cx| me.begin(m2.clone(), window, cx)))
                            .child(div().flex_1().min_w_0().text_size(px(14.5)).line_height(px(22.)).child(m.text.clone())).child(div().flex_none().pt(px(2.)).text_size(px(12.)).text_color(t.soft).child(m.date.get(5..).unwrap_or("").to_string()))
                            .child(div().flex_none().w(px(16.)).pt(px(3.)).when(m.pinned, |d| d.child(icon(Icon::Pin, 15., t.amber))))).into_any_element() })))
            }
            if !v.items.is_empty() { b = b.child(div().px(px(4.)).text_size(px(12.5)).text_color(t.soft).child("点一条就能改。固定的，她整理时不会改也不会删。")) }
        } else {
            if v.undo { b = b.child(div().w_full().flex().items_center().text_size(px(13.5)).text_color(t.soft).child(div().flex_1().min_w_0().child(if self.sure { v.diary.first().map_or("确定要撤销吗？".into(), |d| format!("会撤掉这次：{}　{}", d.0, d.1.first().map_or("", |x| x))) } else { "最近一次改动可以撤销。".into() }))
                .when(self.sure, |d| d.child(ui::word("no", "算了", t.soft).on_click(cx.listener(|m, _, _, cx| { m.sure = false; cx.notify() }))))
                .child(ui::word("undo", if self.busy { "正在撤销…" } else if self.sure { "确定撤销" } else { "撤销" }, if self.sure { t.red } else { t.accent }).on_click(cx.listener(|m, _, _, cx| if m.sure { m.change(json!({ "op": "undo" }), "已撤销", cx) } else { m.sure = true; cx.notify() })))) }
            let line = |s: &str| div().w_full().pt(px(6.)).text_size(px(14.)).line_height(px(21.)).when(s.starts_with("未采纳"), |d| d.text_color(t.soft)).child(s.to_string());
            if !v.today.is_empty() { b = b.child(card().child(div().font_weight(FontWeight::SEMIBOLD).child("今天的流水")).child(div().text_size(px(12.5)).text_color(t.soft).child("她随手记的，之后会整理进长期记忆")).children(v.today.iter().map(|s| line(s)))) }
            b = b.children(v.diary.iter().map(|(n, l)| card().child(div().text_size(px(14.5)).font_weight(FontWeight::SEMIBOLD).child(n.clone())).children(l.iter().map(|s| line(s)))));
            if v.diary.is_empty() { b = b.child(quiet("还没整理过", cx)) }
        }
        page("memory").track_scroll(&self.scroll).child(b)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[core::prelude::v1::test]
    fn shelves() {
        let now = day::now(); let today = day::local(now).0;
        let f = |n: &str, image: bool, ago: f64| (FileInfo { name: n.into(), path: n.into(), image, ..Default::default() }, now - ago * 86400.);
        let l = [f("论文.PDF", false, 0.), f("图.png", true, 0.), f("画图.py", false, 2.), f("笔记 二.md", false, 2.)];
        let names = |k, q: &str| shelf(&l, k, q, today).into_iter().map(|r| r.map_or_else(|d| format!("#{d}"), |f| f.0.name)).collect::<Vec<_>>();
        let old = format!("#{}", day::day_text(today - 2));
        assert_eq!(names(Sort::All, ""), ["#今天", "论文.PDF", "图.png", &old, "画图.py", "笔记 二.md"]);
        assert_eq!((names(Sort::Doc, "pdf"), names(Sort::Pic, "").len(), names(Sort::Other, "")), (vec!["#今天".to_string(), "论文.PDF".into()], 2, vec![old.clone(), "画图.py".into()]));
        assert!(names(Sort::All, "没有").is_empty() && names(Sort::All, "二 笔记").len() == 2);
    }
    #[core::prelude::v1::test]
    fn reads_pages() {
        let a = all(&json!({"items": [{"id": "1", "kind": "do", "name": "看", "paused": false, "repeat": "daily", "next": 5, "last": {"at": 1, "text": "", "ok": false}}], "auto": [{"name": "a", "ok": false}], "quota": [{"name": "周", "left": 60}]}));
        assert!(!a.items[0].remind && !a.items[0].once && a.items[0].last == Some((1., String::new(), false)) && !a.auto[0].3 && a.quota[0].1 == 60 && a.done.is_empty());
        let k = kept(&json!({"cats": ["偏好"], "items": [{"id": "x", "cat": "偏好", "text": "短", "pinned": true}], "today": ["- 一行"], "undo": true}));
        assert!(k.items[0].pinned && k.today == ["一行"] && k.undo && k.diary.is_empty() && all(&Value::Null).items.is_empty() && kept(&Value::Null).cats.is_empty());
    }
}
