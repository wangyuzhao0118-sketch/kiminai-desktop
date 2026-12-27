//! 基米奈桌面版。两位助理独立同步，可以在同一窗口切换或并排。
mod windows;
use windows::Agent;
mod inline;
mod study;
mod sound;
mod cards;
mod chat;
mod coach;
mod agenda;
mod day;
mod edit;
mod forms;
mod input;
mod math;
mod md;
mod net;
mod pdf;
mod plot;
mod rich;
mod strips;
mod session;
mod side;
mod book;
mod store;
mod tex;
mod theme;
mod tray;
mod ui;
mod words;
mod past;
mod work;
mod overview;

use gpui::*;


actions!(app, [Quit, ShowKimi, ShowClaude, TileChats, Preferences]);

/// 测试用：KIMI_TEST 里写 edge（窗口只在屏幕右边露一条）、dark（深色）、narrow（窄窗口）、fake（能连本机的假 mini，另存一份配对）
pub fn flag(k: &str) -> bool { std::env::var("KIMI_TEST").is_ok_and(|v| v.split(',').any(|x| x == k)) }
/// 测试用：被别的窗口盖住时系统不让画，所以让露出来的那一条一直在最上面
fn on_top(first: bool) {
    use std::ffi::{CStr, c_char, c_void};
    type Id = *mut c_void;
    #[link(name = "objc")]
    unsafe extern "C" { fn objc_getClass(n: *const c_char) -> Id; fn sel_registerName(n: *const c_char) -> Id; fn objc_msgSend(); }
    // 只在主线程调用；三个方法都是 AppKit 公开的，参数和返回值照它们的声明写
    unsafe {
        let sel = |n: &CStr| sel_registerName(n.as_ptr());
        let get: extern "C" fn(Id, Id) -> Id = std::mem::transmute(objc_msgSend as *const ());
        let set: extern "C" fn(Id, Id, usize) = std::mem::transmute(objc_msgSend as *const ());
        let app = get(objc_getClass(c"NSApplication".as_ptr()), sel(c"sharedApplication"));
        let win = get(get(app, sel(c"windows")), sel(c"firstObject"));
        if first { set(app, sel(c"setActivationPolicy:"), 1) } // 不进程序坞，才能出现在别人的全屏空间里
        if !win.is_null() {
            if first { set(win, sel(c"setCollectionBehavior:"), 1 | 1 << 8) }
            get(win, sel(c"orderFrontRegardless")); }
    }
}

/// 测试用：假装从访达拖文件进来。临时文件夹里的 drop 第一行写 hover 或 drop，后面每行一个文件；写 copy 就只说现在能不能拷贝，写 key 或 text 就当在键盘上按
fn pretend_drop(w: WindowHandle<windows::Host>, claude: bool, cx: &mut AsyncApp) {
    let p = std::env::temp_dir().join(if claude {"kiminai-test/claude-drop"} else {"kiminai-test/drop"});
    let Ok(s) = std::fs::read_to_string(&p) else { return };
    std::fs::remove_file(p).ok();
    let mut l = s.lines(); let how = l.next().unwrap_or("").to_string(); let paths = ExternalPaths(l.map(std::path::PathBuf::from).collect());
    let position = point(px(300.), px(300.));
    cx.update(|cx| cx.defer(move |cx| { w.update(cx, |host, window, cx| {
        if how == "pressure" { return host.pressure(cx); }
        if how == "probe" { return host.probe(window,cx); }
        if how == "study-scroll" {
            if let Some(y) = paths.paths().first().and_then(|v| v.to_str()?.parse::<f32>().ok()).filter(|v| v.is_finite()) {
                host.test_study_scroll(y,cx);
            }
            return
        }
        window.defer(cx, move |window, cx| {
        if how == "scroll" {
            if let Some(y) = paths.paths().first().and_then(|v| v.to_str()?.parse::<f32>().ok()) {
                window.dispatch_event(PlatformInput::Scroll(ScrollEvent {
                    position, delta: ScrollDelta::Pixels(point(px(0.),px(y))), ..Default::default()
                }),cx);
            }
            return
        }
        if how == "resize" {
            if let Some(width)=paths.paths().first().and_then(|v|v.to_str()?.parse::<u16>().ok()) {
                window.resize(size(px(width.clamp(420,1400) as f32),px(840.)));
            }
            return
        }
        if matches!(how.as_str(), "click"|"select"|"right"|"double"|"drag") {
            let clicks=match how.as_str(){"select"=>3,"double"=>2,_=>1};
            let button=if how=="right"{MouseButton::Right}else{MouseButton::Left};
            let xy: Vec<f32> = paths.paths().iter().filter_map(|v| v.to_str()?.parse().ok()).collect();
            if let [x,y,..] = xy[..] {
                let position = point(px(x),px(y));
                window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                    button, position, modifiers: Default::default(), click_count: clicks, first_mouse: false
                }),cx);
                if how=="drag" && let Some(x2)=xy.get(2).copied(){
                    window.defer(cx,move|window,cx|{
                    let position=point(px(x2),px(y));
                    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent{position,pressed_button:Some(button),modifiers:Default::default(),..Default::default()}),cx);
                    window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent{button,position,modifiers:Default::default(),click_count:1}),cx);
                    });
                    return
                }
                window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                    button, position, modifiers: Default::default(), click_count: clicks
                }),cx);
            }
            return
        }
        // key 后面每行一个按键，比如 cmd-f；text 就当从键盘打进去
        if how == "key" || how == "text" { for x in paths.paths() { let x: &'static str = x.to_string_lossy().into_owned().leak(); if how == "key" { if let Ok(k) = Keystroke::parse(x) { window.dispatch_keystroke(k, cx); } } else { for c in x.chars() { window.dispatch_keystroke(Keystroke { key: c.to_string(), key_char: Some(c.to_string()), ..Default::default() }, cx); } } } return; }
        if how == "copy" { return eprintln!("能拷贝：{}", window.is_action_available(&input::Copy, cx)); }
        window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Entered { position, paths }), cx);
        if how == "drop" { window.defer(cx,move |window,cx| {
            window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Submit { position }), cx);
            window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Ended), cx);
        }); }
    }) }).ok(); }));
}

fn main() {
    let Some(instance) = windows::Instance::claim().expect("无法打开聊天窗口") else { return };
    let platform = gpui_platform::current_platform(false);
    let fonts = platform.text_system();
    Application::with_platform(platform).run(move |cx: &mut App| {
        session::init(cx);
        strips::init(fonts, cx);
        input::bind_keys(cx);
        chat::bind_keys(cx);
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-1", ShowKimi, None), KeyBinding::new("cmd-2", ShowClaude, None),
            KeyBinding::new("cmd-3", TileChats, None), KeyBinding::new("cmd-,", Preferences, None)]);
        store::Store::start(cx);
        theme::init(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_app_quit(|cx| {
            for owner in Agent::ALL { owner.store(cx).read(cx).write_cards() }
            async {}
        }).detach();
        cx.set_menus([
            Menu::new("基米奈").items([MenuItem::action("设置…", Preferences),MenuItem::separator(),MenuItem::action("退出基米奈", Quit)]),
            Menu::new("窗口").items([MenuItem::action("基米奈", ShowKimi),
                MenuItem::action("Claude", ShowClaude), MenuItem::action("并排或合并窗口", TileChats)]),
            Menu::new("会话").items([MenuItem::action("命令面板…",chat::Commands),MenuItem::action("输入工具",chat::ComposeTools),MenuItem::action("沉浸阅读",chat::Immerse),MenuItem::separator(),MenuItem::action("开始新的一段", chat::NewTalk), MenuItem::action("搜索聊天", chat::Search), MenuItem::action("显示或收起左栏", chat::Side), MenuItem::separator(), MenuItem::action("关掉右边这一页", chat::CloseTab)]),
            Menu::new("编辑").items([
                MenuItem::os_action("撤销", input::Undo, OsAction::Undo), MenuItem::os_action("重做", input::Redo, OsAction::Redo), MenuItem::separator(),
                MenuItem::os_action("剪切", input::Cut, OsAction::Cut), MenuItem::os_action("拷贝", input::Copy, OsAction::Copy), MenuItem::os_action("粘贴", input::Paste, OsAction::Paste), MenuItem::os_action("全选", input::SelectAll, OsAction::SelectAll),
            ]),
        ]);
        windows::start(instance,cx);
        if flag("edge") {
            cx.spawn(async move |cx| {
                let mut first = true;
                loop {
                    cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
                    if flag("fake") {
                        let [one, two] = cx.update(|cx| windows::test_windows(cx));
                        if let Some(w) = one { pretend_drop(w, false, cx) }
                        if let Some(w) = two { pretend_drop(w, true, cx) }
                    }
                    on_top(first); first = false
                }
            }).detach();
        } else { cx.activate(true) }
    });
}

fn options(owner: Agent, cx: &App) -> WindowOptions {
    let mut bounds = Bounds::centered(None, size(px(if flag("narrow") { 440. } else if flag("mid") { 880. } else { 1320. }), px(840.)), cx);
    let edge = flag("edge");
    if !edge && let Some(previous) = session::bounds(cx) { bounds = previous; }
    if let Some(d) = cx.primary_display().filter(|_| edge) { bounds.origin.x = d.bounds().right() - px(4.) }
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        focus: !edge,
        // AppKit sends scroll (including momentum) to the window under the
        // pointer, even when the other chat has keyboard focus. Pace both
        // by their display link. Idle windows have no animation loop and
        // GPUI's low-power and thermal limits still take precedence.
        inactive_frame_interval: None,
        window_min_size: Some(size(px(420.), px(480.))),
        titlebar: Some(TitlebarOptions { title: Some(owner.title().into()), appears_transparent: true, traffic_light_position: Some(point(px(20.), px(23.))) }),
        ..Default::default()
    }
}
