//! One live page per assistant. Windows only determine which pages are visible.
//! An async reply, edit or upload never looks at the active window to find its owner.
use gpui::{prelude::*, *};
use std::{fs::{self, File}, path::PathBuf, time::Duration};
use crate::{flag, chat::Page};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Agent { #[default] Kimi, Claude }

impl Agent {
    pub const ALL: [Self; 2] = [Self::Kimi, Self::Claude];
    pub fn claude(self) -> bool { self == Self::Claude }
    pub fn other(self) -> Self { if self.claude() { Self::Kimi } else { Self::Claude } }
    pub fn name(self) -> &'static str { if self.claude() { "Claude" } else { "基米奈" } }
    pub fn who(self) -> &'static str { if self.claude() { "claude" } else { "kimi" } }
    pub fn cards(self) -> &'static str { if self.claude() { "claude-cards.json" } else { "cards.json" } }
    pub fn title(self) -> &'static str { if self.claude() { "Claude · 基米奈" } else { "基米奈" } }

    fn page(self, cx: &App) -> Entity<Page> { cx.global::<Desk>().pages[self as usize].clone() }
    pub fn visible(self, cx: &App) -> bool { self.window(cx).is_some() }
    fn window(self, cx: &App) -> Option<WindowHandle<Host>> {
        cx.global::<Desk>().visible[self as usize].map(WindowHandle::new)
    }
}

pub fn dir() -> PathBuf {
    if flag("fake") { std::env::temp_dir().join("kiminai-test") }
    else { PathBuf::from(std::env::var_os("HOME").expect("HOME")).join("Library/Application Support/基米奈") }
}

unsafe extern "C" {
    fn kimi_reduce_motion() -> bool;
    fn kimi_prepare_split(claude: bool) -> bool;
    fn kimi_tile(preview: bool);
    fn kimi_restore(claude: bool, preview: bool);
}

pub fn reduced()->bool{unsafe{kimi_reduce_motion()}}
struct Desk {
    pages: [Entity<Page>; 2],
    visible: [Option<WindowId>; 2],
    opening: bool,
    restore_split: bool,
}
impl Global for Desk {}

/// 一位开始念，另一位就停，免得两个声音叠在一起
pub fn hush(speaker: Agent, cx: &mut App) {
    speaker.other().page(cx).update(cx, |p,cx| if p.speech.take().is_some() { cx.notify() });
}

pub fn split(cx: &App) -> bool { cx.global::<Desk>().visible.iter().all(Option::is_some) }

pub struct Host {
    owner: Agent,
    transition: usize,
}

impl Host {
    pub fn test_study_scroll(&self, delta: f32, cx: &mut App) {
        self.owner.store(cx).update(cx, |_,cx| cx.emit(crate::store::Did::StudyScroll(delta)));
    }

    pub fn pressure(&self,cx:&mut App) {
        self.owner.page(cx).update(cx, |p,cx| p.release_caches(cx));
        crate::strips::probe(cx);
    }
    pub fn probe(&self, window: &Window, cx: &App) {
        let p=self.owner.page(cx).read(cx);
        p.probe(window,cx);
        if p.settings {eprintln!("feedback settings {:?}", (0..=5).map(crate::sound::get).collect::<Vec<_>>())}
    }

    fn select(&mut self, target: Agent, window: &mut Window, cx: &mut Context<Self>) {
        if target != self.owner {
            cx.set_global(crate::rich::Grab(None));
            self.owner.page(cx).update(cx, |p,cx| p.detach(Some(window),cx));
            let visible = &mut cx.global_mut::<Desk>().visible;
            visible[target as usize] = visible[self.owner as usize].take();
            self.owner = target;
            crate::sound::role(target,"switch");
            crate::session::layout(target,false,cx);
            window.set_window_title(target.title());
            target.page(cx).update(cx, |p,cx| p.attach(window,cx));
            self.transition = self.transition.wrapping_add(1);
            cx.notify();
        }
        if !flag("edge") { window.activate_window(); }
        if flag("fake") { eprintln!("show {:?} {:?}", self.owner, window.window_handle().window_id()); }
    }
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::begin(self.owner, window.appearance(), cx);
        let reduce = cx.reduce_motion() || unsafe { kimi_reduce_motion() }
            || Agent::ALL.into_iter().any(|a| a.store(cx).read(cx).reduced());
        let tint=crate::theme::preference(self.owner.other(),window.appearance(),cx).accent;
        let distance = if self.owner.claude() { 8.0 } else { -8.0 };
        let pane = div().id(self.owner.who()).relative().size_full().child(self.owner.page(cx));
        let content = if self.transition == 0 || reduce {
            pane.into_any_element()
        } else {
            pane.with_animation(("switch", self.transition), Animation::new(Duration::from_millis(155)),
                move |d, t| {
                    let remaining = (1. - t).powi(3);
                    d.opacity(1. - 0.19 * remaining).left(px(distance * remaining)).when(remaining>0.,|d|d.child(div().absolute().inset_0().bg(tint.opacity(0.095*remaining))))
                }).into_any_element()
        };
        div().size_full().bg(t.back).overflow_hidden()
            .on_action(cx.listener(|_, _: &crate::ShowKimi, _, cx| show(Agent::Kimi,false,cx)))
            .on_action(cx.listener(|_, _: &crate::ShowClaude, _, cx| show(Agent::Claude,false,cx)))
            .on_action(cx.listener(|host, _: &crate::TileChats, _, cx| toggle(host.owner,cx)))
            .child(content).when(!window.is_window_active(),|d|d.child(div().absolute().inset_0().bg(t.back.opacity(0.075))))
    }
}

// Defer navigation so a button or key listener can release the current page first.
pub fn show(target: Agent, approval: bool, cx: &mut App) {
    cx.defer(move |cx| {
        if cx.global::<Desk>().opening { return }
        if approval {
            target.store(cx).update(cx, |s,cx| { s.hidden = None; cx.notify() });
        }
        if let Some(w) = target.window(cx).or_else(|| target.other().window(cx)) {
            w.update(cx, |host,window,cx| host.select(target,window,cx)).ok();
        }
    });
}

pub fn toggle(owner: Agent, cx: &mut App) {
    cx.defer(move |cx| {
        if cx.global::<Desk>().opening || owner.window(cx).is_none() { return }
        if let Some(peer) = owner.other().window(cx) {
            // Keep the initiating window, including its native focus. Closing either
            // window via the red button follows the same restoration path below.
            peer.update(cx, |host,w,cx| {
                host.owner.page(cx).update(cx, |p,cx| p.detach(Some(w),cx));
                w.remove_window();
            }).ok();
        } else if unsafe { kimi_prepare_split(owner.claude()) } {
            open(owner.other(), true, cx);
        } else {
            owner.store(cx).update(cx, |s,cx| s.tell("请先退出全屏，并在较宽的屏幕上并排",cx));
        }
    });
}

fn closed(cx: &mut App, id: WindowId) {
    let Some(owner) = Agent::ALL.into_iter().find(|a| cx.global::<Desk>().visible[*a as usize] == Some(id)) else { return };
    cx.global_mut::<Desk>().visible[owner as usize] = None;
    owner.page(cx).update(cx, |p,cx| p.detach(None,cx));
    let keep = owner.other();
    if keep.window(cx).is_some() {
        crate::session::layout(keep,false,cx);
        unsafe { kimi_restore(keep.claude(), flag("edge")) }
        cx.refresh_windows();
        if flag("fake") { eprintln!("merged {:?}", keep); }
    } else { cx.quit() }
}

fn open(owner: Agent, second: bool, cx: &mut App) {
    cx.global_mut::<Desk>().opening = true;
    let opened = cx.open_window(crate::options(owner,cx), move |window,cx| {
        let id = window.window_handle().window_id();
        cx.global_mut::<Desk>().visible[owner as usize] = Some(id);
        window.set_window_title(owner.title());
        window.on_window_should_close(cx, |_,_| true);
        owner.page(cx).update(cx, |p,cx| p.attach(window,cx));
        if flag("fake") { eprintln!("opened {owner:?} {id:?}"); }
        cx.new(|cx| {
            cx.observe_window_bounds(window, |_: &mut Host, w, cx| crate::session::screen(w,cx)).detach();
            cx.observe_window_activation(window, |host, w, cx| {
                if w.is_window_active() { crate::session::layout(host.owner,split(cx),cx); }
            }).detach();
            Host { owner, transition: 0 }
        })
    });
    cx.spawn(async move |cx| {
        let result = opened.await;
        cx.update(|cx| {
            cx.global_mut::<Desk>().opening = false;
            match result {
                Ok(_) if second && split(cx) => {
                    crate::session::layout(owner.other(),true,cx);
                    unsafe { kimi_tile(flag("edge")) }
                    cx.refresh_windows();
                }
                Ok(_) if !second => {
                    let tiled=std::mem::take(&mut cx.global_mut::<Desk>().restore_split);
                    crate::session::layout(owner,tiled,cx);
                    if tiled { toggle(owner,cx) }
                }
                Ok(_) => (),
                Err(_) if second => owner.other().store(cx).update(cx, |s,cx| s.tell("无法打开并排窗口",cx)),
                Err(e) => { eprintln!("无法建立窗口 {e}"); cx.quit() }
            }
        });
    }).detach();
}

pub fn start(instance: Instance, cx: &mut App) {
    let pages = Agent::ALL.map(|a| cx.new(|cx| Page::new(a,cx)));
    let (saved,restore_split)=crate::session::restore(cx);
    let target = if std::env::args_os().any(|a| a=="--claude" || a=="--kimi") { instance.target } else { saved };
    cx.set_global(Desk { pages, visible: [None; 2], opening: false, restore_split });
    cx.on_window_closed(closed).detach();
    open(target, false, cx);
    cx.spawn(async move |cx| instance.watch(cx).await).detach();
}

// The test harness addresses the only window as "drop", and both by owner when tiled.
pub fn test_windows(cx: &App) -> [Option<WindowHandle<Host>>; 2] {
    let k = Agent::Kimi.window(cx);
    let c = Agent::Claude.window(cx);
    [k.or(c), if k.is_some() { c } else { None }]
}

pub struct Instance {
    _lock: File,
    request: PathBuf,
    target: Agent,
}

impl Instance {
    pub fn claim() -> std::io::Result<Option<Self>> {
        let target = if std::env::args_os().any(|s| s == "--claude") { Agent::Claude } else { Agent::Kimi };
        let dir = dir();
        fs::create_dir_all(&dir)?;
        let lock = File::options().create(true).truncate(false).write(true).open(dir.join("desktop.lock"))?;
        let request = dir.join("desktop.show");
        match lock.try_lock() {
            Ok(()) => {
                let _ = fs::remove_file(&request);
                Ok(Some(Self { _lock: lock, request, target }))
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                let tmp = request.with_extension(format!("{}.tmp", std::process::id()));
                fs::write(&tmp, target.who())?;
                fs::rename(tmp,request)?;
                Ok(None)
            }
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }
    async fn watch(self, cx: &mut AsyncApp) {
        let active = self.request.with_extension("reading");
        loop {
            cx.background_executor().timer(Duration::from_millis(150)).await;
            if self.request.exists() && fs::rename(&self.request,&active).is_ok() {
                let req = fs::read_to_string(&active).unwrap_or_default();
                let _ = fs::remove_file(&active);
                if let Some(target) = Agent::ALL.into_iter().find(|a| a.who() == req) {
                    cx.update(|cx| show(target,false,cx));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
use super::Agent;
#[test]
fn assistants_have_distinct_pages_and_caches() {
    for (index, owner) in Agent::ALL.into_iter().enumerate() {
        assert_eq!(index, owner as usize);
        assert_eq!(owner.other().other(), owner);
        assert_ne!(owner.cards(),owner.other().cards());
        assert_ne!(owner.title(),owner.other().title());
    }
}
}
