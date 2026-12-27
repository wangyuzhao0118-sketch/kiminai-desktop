//! A bounded local checkpoint. No credentials, conversation bodies or auto-send.
use crate::{store, windows::{Agent, dir}};
use gpui::*;
use serde_json::{json, Value};
use std::{cell::{Cell,RefCell}, sync::{Arc,Mutex}, time::Duration};

struct Session {
    data: RefCell<Value>,
    pending: Cell<bool>,
    revision: Cell<u64>,
    disk: Arc<Mutex<u64>>,
}
impl Global for Session {}

pub fn init(cx: &mut App) {
    let value = store::load(dir().join("session.json"));
    let data = if value["version"] == 1 && value["pages"].is_object() {
        value
    } else { json!({"version":1,"pages":{}}) };
    cx.set_global(Session { data: RefCell::new(data), pending: Cell::new(false),
        revision: Cell::new(0), disk: Default::default() });
    cx.on_app_quit(|cx| {
        snapshot(cx)();
        async {}
    }).detach();
}
fn snapshot(cx: &App) -> impl FnOnce() + Send + 'static + use<> {
    let state = cx.global::<Session>();
    state.pending.set(false);
    let rev = state.revision.get() + 1;
    state.revision.set(rev);
    let value = state.data.borrow().clone();
    let disk = state.disk.clone();
    move || {
        let mut written = disk.lock().unwrap_or_else(|e| e.into_inner());
        if *written < rev {
            if store::save(&dir().join("session.json"), &value).is_ok() {
                *written = rev;
            } else { eprintln!("未能保存本机阅读位置") }
        }
    }
}
fn changed(cx: &mut App) {
    if cx.global::<Session>().pending.replace(true) { return }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(360)).await;
        let write = cx.update(|cx| snapshot(cx));
        cx.background_executor().spawn(async move { write() }).await
    }).detach();
}

pub fn get(key: &str, cx: &App) -> Value {
    cx.global::<Session>().data.borrow()["pages"][key].clone()
}
pub fn set(key: &str, name: &str, value: Value, cx: &mut App) {
    {
        let mut v = cx.global::<Session>().data.borrow_mut();
        let pages = v["pages"].as_object_mut().unwrap();
        let page = pages.entry(key).or_insert_with(||json!({}));
        if !page.is_object() { *page=json!({}); }
        if page[name] == value { return }
        page[name] = value;
        page["at"] = json!(crate::day::now());
        if pages.len() > 64 {
            let oldest = pages.iter().filter(|(k,_)| k.as_str()!=key)
                .min_by(|a,b| a.1["at"].as_f64().unwrap_or_default().total_cmp(&b.1["at"].as_f64().unwrap_or_default()))
                .map(|(k,_)| k.clone());
            if let Some(k) = oldest { pages.remove(&k); }
        }
    }
    changed(cx);
}
pub fn layout(owner: Agent, split: bool, cx: &mut App) {
    {
        let mut v = cx.global::<Session>().data.borrow_mut();
        v["owner"] = json!(owner.who());
        v["split"] = json!(split);
    }
    changed(cx)
}
pub fn screen(window: &Window, cx: &mut App) {
    if crate::flag("edge") || crate::windows::split(cx) || window.is_fullscreen() { return }
    let b = window.bounds();
    cx.global::<Session>().data.borrow_mut()["window"] = json!([
        f32::from(b.left()),f32::from(b.top()),f32::from(b.size.width),f32::from(b.size.height)]);
    changed(cx)
}
pub fn restore(cx: &App) -> (Agent,bool) {
    let v = cx.global::<Session>().data.borrow();
    (if v["owner"]=="claude" { Agent::Claude } else { Agent::Kimi }, v["split"]==true)
}
pub fn bounds(cx:&App) -> Option<Bounds<Pixels>> {
    let data = cx.global::<Session>().data.borrow();
    let v = data["window"].as_array()?;
    let [a,b,w,h] = v.as_slice() else { return None };
    let (x,y,w,h) = (a.as_f64()? as f32,b.as_f64()? as f32,w.as_f64()? as f32,h.as_f64()? as f32);
    let screen = cx.displays().into_iter().map(|d| d.bounds())
        .find(|b| b.contains(&point(px(x+w/2.),px(y+h/2.))))?;
    let w=px(w.max(420.)).min(screen.size.width);
    let h=px(h.max(480.)).min(screen.size.height);
    Some(Bounds::new(point(px(x).clamp(screen.left(),screen.right()-w),
        px(y).clamp(screen.top(),screen.bottom()-h)),size(w,h)))
}
