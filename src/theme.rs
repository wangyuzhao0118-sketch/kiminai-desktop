//! 颜色和手机 App 一样，跟着系统的浅色、深色走。
use gpui::{App, Global, Hsla, WindowAppearance, rgb};

#[derive(Clone, Copy)]
pub struct Theme { owner: crate::Agent, pub back: Hsla, pub card: Hsla, pub line: Hsla, pub text: Hsla, pub soft: Hsla, pub mine: Hsla, pub accent: Hsla, pub on: Hsla, pub green: Hsla, pub amber: Hsla, pub red: Hsla, pub sheet: Hsla, pub edge: Hsla, pub second: Hsla, pub dark: bool }
// GPUI paints each window synchronously. Only drawing helpers use this palette.
// Store access and event handlers always use their own explicit owner.
struct Palette(std::cell::Cell<Theme>);
impl Global for Palette {}
pub fn init(cx: &mut App) {
    let initial = preference(crate::Agent::Kimi, cx.window_appearance(), cx);
    cx.set_global(Palette(std::cell::Cell::new(initial)));
}
pub fn begin(owner: crate::Agent, a: WindowAppearance, cx: &App) -> Theme {
    let t = preference(owner, a, cx);
    cx.global::<Palette>().0.set(t);
    t
}
impl Theme {
    pub fn of(owner: crate::Agent, a: WindowAppearance) -> Self {
        let c = |x: u32| Hsla::from(rgb(x));
        if owner.claude() {
            return match a {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => Theme { owner, back:c(0x211B18),card:c(0x2D2521),line:c(0x473930),text:c(0xF6EDE5),soft:c(0xBEACA0),mine:c(0x6A3925),accent:c(0xFFA67D),on:c(0x35180D),green:c(0x8CC49F),amber:c(0xE4BD7C),red:c(0xFF9692),sheet:c(0x352C27),edge:c(0x655146),second:c(0xAB9DFC),dark:true },
                _ => Theme { owner, back:c(0xFCF8F3),card:c(0xFFFFFF),line:c(0xEDE1D7),text:c(0x33251F),soft:c(0x786155),mine:c(0xF9DFCF),accent:c(0xB04C24),on:c(0xFFFFFF),green:c(0x367650),amber:c(0x945900),red:c(0xAC3437),sheet:c(0xFFFFFF),edge:c(0xDBC4B6),second:c(0x7560CA),dark:false }
            }
        }
        match a {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Theme { owner, back: c(0x11121B), card: c(0x1B1D2A), line: c(0x2B2E40), text: c(0xECEAF5), soft: c(0x9A9CB3), mine: c(0x4A3F86), accent: c(0xA99BF5), on: c(0x17132E), green: c(0x6FB58A), amber: c(0xD9A859), red: c(0xF08C8C), sheet: c(0x222434), edge: c(0x474A63), second: c(0xC77A2C), dark: true },
            _ => Theme { owner, back: c(0xF6F5FB), card: c(0xFFFFFF), line: c(0xE2DFF0), text: c(0x232033), soft: c(0x69667F), mine: c(0xDCD5FB), accent: c(0x6450D2), on: c(0xFFFFFF), green: c(0x3C8F5C), amber: c(0x955800), red: c(0xB3363C), sheet: c(0xFFFFFF), edge: c(0xC6C1DE), second: c(0xB8610B), dark: false },
        }
    }
}
impl Theme { /// 图里的线：深色时要比按钮的紫色深一点
    pub fn ink(&self, k: usize) -> Hsla { if k > 0 { self.second } else if self.dark && !self.owner.claude() { rgb(0x8F7FEE).into() } else { self.accent } }
    pub fn tint(&self) -> Hsla { self.accent.opacity(0.13) } }
pub fn theme(cx: &App) -> Theme { cx.global::<Palette>().0.get() }

pub fn preference(owner: crate::Agent, a:WindowAppearance,cx:&App) -> Theme {
    let store=owner.store(cx);
    match store.read(cx).kept("ui:theme") {
        Some("dark") => Theme::of(owner, WindowAppearance::Dark),
        Some("light") => Theme::of(owner, WindowAppearance::Light),
        _ => Theme::of(owner, if crate::flag("dark") { WindowAppearance::Dark } else { a })
    }
}
