//! Reusable text strips for the Metal image atlas. The GPUI line remains the
//! authority for layout, selection, hit testing and all cache misses.
use gpui::{App, Bounds, ContentMask, FontId, Global, GlyphId, Hsla, Pixels, PlatformTextSystem,
    Point, PowerMode, RenderGlyphParams, RenderImage, Rgba, ShapedLine, ThermalState,
    Window, WindowId, SUBPIXEL_VARIANTS_X, point, px, size};
use std::{cell::{Cell, RefCell}, collections::VecDeque, sync::{Arc, OnceLock, Weak,
    mpsc::{SyncSender, sync_channel}}, time::Duration};

const LIMIT: usize = 16 * 1024 * 1024;
const MAX_JOBS: usize = 32;
type ResultSlot = OnceLock<Option<Sprite>>;

struct Sprite {
    data: Arc<RenderImage>,
    // Device pixel offsets from the baseline, including italic overhang.
    left: i32,
    top: i32,
}
struct Job {
    px_size: Pixels,
    scale: f32,
    color: Hsla,
    glyphs: Vec<(FontId, GlyphId, f32)>,
    max_bytes: usize,
    dest: Weak<ResultSlot>,
}
struct Pool {
    send: SyncSender<Job>,
    live: VecDeque<(Arc<ResultSlot>, usize)>,
    bytes: usize,
    budget: usize,
    warm: usize,
    uploads: usize,
    reserve: usize,
    hits: u64,
    prepared: u64,
    uploaded: u64,
    reused: u64,
}
impl Pool {
    fn new(send: SyncSender<Job>) -> Self {
        Self {
            send, live: VecDeque::new(), bytes: 0, budget: 0, warm: 0,
            uploads: 0, reserve: 0, hits: 0, prepared: 0, uploaded: 0, reused: 0,
        }
    }

    // Reserve a conservative size while work is queued. Account actual
    // pixels on pressure, dropping stale layouts before live ones.
    fn trim(&mut self) {
        self.bytes = 0;
        self.live.retain_mut(|(slot, bytes)| {
            if Arc::weak_count(slot) == 0 { return false }
            if let Some(result) = slot.get() {
                *bytes = result.as_ref().and_then(|s| s.data.as_bytes(0)).map_or(0, |v| v.len());
            }
            self.bytes += *bytes;
            true
        });
        while self.bytes > LIMIT || self.live.len() > 256 {
            if let Some((_, bytes)) = self.live.pop_front() { self.bytes -= bytes }
        }
    }
}
pub struct Cache(RefCell<Pool>);
impl Global for Cache {}

pub fn init(fonts: Arc<dyn PlatformTextSystem>, cx: &mut App) {
    let (send, recv) = sync_channel::<Job>(MAX_JOBS);
    // One bounded, non-blocking queue. Never wait for rasterization on input.
    if std::thread::Builder::new().name("chat-text".into()).spawn(move || {
        while let Ok(job) = recv.recv() {
            if let Some(dest) = job.dest.upgrade() {
                let _ = dest.set(job.render(&*fonts));
            }
        }
    }).is_ok() {
        cx.set_global(Cache(RefCell::new(Pool::new(send))));
    }
}

fn quotas(interval: Duration, saving: bool) -> (usize, usize) {
    // At 120 Hz a frame has half the time available at 60 Hz.
    let n = (interval.as_micros() / 680).clamp(6, 24) as usize;
    if saving { (4, 0) } else { (n, n / 2) }
}

pub fn begin(window: &Window, cx: &App) {
    let Some(cache) = cx.try_global::<Cache>() else { return };
    let saving = cx.power_mode() == PowerMode::LowPower
        || matches!(cx.thermal_state(), ThermalState::Serious | ThermalState::Critical);
    let period = window.refresh_interval(cx).unwrap_or(Duration::from_micros(16_667));
    let mut p = cache.0.borrow_mut();
    (p.budget, p.warm) = quotas(period, saving);
    p.uploads = (p.budget / 3).max(1);
    p.reserve = p.uploads.div_ceil(2);
}

pub fn release(cx:&App) {
    if let Some(cache)=cx.try_global::<Cache>() {
        let mut p=cache.0.borrow_mut();
        p.live.clear();
        p.bytes=0;
        p.warm=0;
        p.budget=0;
    }
}

pub fn probe(cx: &App) {
    if let Some(c) = cx.try_global::<Cache>() {
        let p = c.0.borrow();
        eprintln!("strips hits={} ahead={} uploaded={} reused={} bytes={}", p.hits,p.prepared,p.uploaded,p.reused,p.bytes);
    }
}

pub struct Strip {
    color: Hsla,
    // Owned by the shaped fragment, so reflow, recoloring, new text and
    // display-scale changes cannot hit a strip from an earlier layout.
    slot: RefCell<Weak<ResultSlot>>,
    phase: Cell<f32>,
    ahead: Cell<bool>,
    atlas: Cell<Option<WindowId>>,
}

impl Strip {
    pub fn new(s: &ShapedLine, color: Hsla, strike: bool) -> Option<Self> {
        // Native painting is cheaper for labels. Leave complex baselines,
        // decorated runs and multi-color emoji entirely to the text renderer.
        let count = s.runs.iter().map(|r| r.glyphs.len()).sum::<usize>();
        if strike || !(8..=256).contains(&count)
            || s.runs.iter().flat_map(|r| &r.glyphs).any(|g| g.is_emoji || g.position.y != px(0.))
        { return None }
        Some(Self { color, slot: Default::default(), phase: Cell::new(0.), ahead: Cell::new(false), atlas: Cell::new(None) })
    }

    fn get(&self, s: &ShapedLine, x: Pixels, scale: f32, ahead: bool, cache: &Cache)
        -> Option<Arc<ResultSlot>>
    {
        let phase = (f32::from(x) * scale).rem_euclid(1.);
        if self.phase.get() == phase && let Some(existing) = self.slot.borrow().upgrade() {
            return Some(existing)
        }
        let mut p = cache.0.borrow_mut();
        if p.budget == 0 || (ahead && p.warm == 0) { return None }
        let em = f32::from(s.font_size) * scale;
        let w = f32::from(s.width()) * scale;
        if !(1.0..=96.).contains(&em) || !(1.0..=3072.).contains(&w) { return None }
        let max_bytes = (w + em * 2.).ceil() as usize * (em * 2.).ceil() as usize * 4;
        let slot = Arc::new(OnceLock::new());
        let glyphs = s.runs.iter().flat_map(|r| r.glyphs.iter().map(move |g|
            (r.font_id, g.id, phase + f32::from(g.position.x) * scale))).collect();
        let job = Job { px_size: s.font_size, scale, color: self.color, glyphs, max_bytes,
            dest: Arc::downgrade(&slot) };
        if p.send.try_send(job).is_err() { p.budget = 0; return None }
        p.budget -= 1;
        if ahead { p.warm -= 1; p.prepared += 1 }
        self.ahead.set(ahead);
        self.atlas.set(None);
        self.phase.set(phase);
        *self.slot.borrow_mut() = Arc::downgrade(&slot);
        p.bytes += max_bytes;
        p.live.push_back((slot.clone(), max_bytes));
        if p.bytes > LIMIT || p.live.len() > 256 { p.trim(); }
        Some(slot)
    }

    pub fn prepare(&self, s: &ShapedLine, x: Pixels, window: &mut Window, cache: &Cache) {
        if cache.0.borrow().warm == 0 { return }
        if self.atlas.get() == Some(window.window_handle().window_id())
            && self.slot.borrow().strong_count() != 0 { return }
        // An empty clip lets GPUI upload the texture but emit no visible
        // geometry or hitboxes. Reserve most uploads for visible lines.
        window.with_content_mask(Some(ContentMask::default()), |window| {
            self.draw(s, point(x, px(0.)), window, cache, true);
        });
    }

    pub fn draw(&self, s: &ShapedLine, base: Point<Pixels>, window: &mut Window, cache: &Cache, ahead: bool) -> bool {
        let scale = window.scale_factor();
        let Some(slot) = self.get(s, base.x, scale, ahead, cache) else { return false };
        let Some(Some(sprite)) = slot.get() else { return false };
        let id = window.window_handle().window_id();
        if self.atlas.get() != Some(id) {
            let mut p = cache.0.borrow_mut();
            if p.uploads == 0 || (ahead && p.uploads <= p.reserve) { return false }
            p.uploads -= 1;
        }
        let sz = sprite.data.size(0);
        let x = (f32::from(base.x) * scale).floor() + sprite.left as f32;
        let y = snap(f32::from(base.y) * scale) + sprite.top as f32;
        let rect = Bounds::new(point(px(x / scale), px(y / scale)),
            size(px(sz.width.0 as f32 / scale), px(sz.height.0 as f32 / scale)));
        if window.paint_image(rect, rect, Default::default(), sprite.data.clone(), 0, false).is_err() {
            return false
        }
        let mut p = cache.0.borrow_mut();
        self.atlas.set(Some(id));
        if ahead { p.uploaded += 1; return true }
        p.hits += 1;
        if self.ahead.replace(false) { p.reused += 1 }
        true
    }
}

// Match GPUI's quarter-pixel horizontal positioning and half-toward-zero
// baseline rounding. Vertical scrolling changes only the sprite origin.
fn snap(v: f32) -> f32 { (v.abs() - 0.5).ceil().copysign(v) }

impl Job {
    fn render(self, fonts: &dyn PlatformTextSystem) -> Option<Sprite> {
        let mut masks = Vec::with_capacity(self.glyphs.len());
        let (mut left, mut top, mut right, mut bottom) = (i32::MAX,i32::MAX,i32::MIN,i32::MIN);
        let dilation = fonts.glyph_dilation_for_color(self.color);
        for (font_id, glyph_id, x) in self.glyphs {
            let steps = SUBPIXEL_VARIANTS_X as f32;
            let x = snap(x * steps) / steps;
            let params = RenderGlyphParams {
                font_id, glyph_id, font_size: self.px_size, scale_factor: self.scale,
                subpixel_variant: point((x.fract() * steps) as u8, 0),
                is_emoji: false, subpixel_rendering: false, dilation,
            };
            let b = fonts.glyph_raster_bounds(&params).ok()?;
            if b.size.width.0 == 0 || b.size.height.0 == 0 { continue }
            if b.size.width.0 > 512 || b.size.height.0 > 512 { return None }
            let (sz, mask) = fonts.rasterize_glyph(&params, b).ok()?;
            let (x,y) = (x as i32 + b.origin.x.0, b.origin.y.0);
            let (w,h) = (sz.width.0, sz.height.0);
            if w <= 0 || h <= 0 || mask.len() != (w*h) as usize { return None }
            left = left.min(x);
            top = top.min(y);
            right = right.max(x+w);
            bottom = bottom.max(y+h);
            masks.push((x,y,w,mask));
        }
        if masks.is_empty() { return None }
        let (w,h) = ((right-left) as usize,(bottom-top) as usize);
        if w*h*4 > self.max_bytes { return None }
        let rgb: Rgba = self.color.into();
        let byte = |v: f32| (v * 255.).round() as u8;
        // RenderImage expects straight-alpha BGRA. Retain the foreground
        // color at transparent pixels too, to avoid fringes at tile edges.
        let mut data = [byte(rgb.b), byte(rgb.g), byte(rgb.r), 0].repeat(w*h);
        for (x,y,width,mask) in masks {
            for (j, row) in mask.chunks_exact(width as usize).enumerate() {
                let start = ((y-top) as usize+j)*w + (x-left) as usize;
                for (pixel, &a) in data[start*4..].chunks_exact_mut(4).zip(row) {
                    let a = (a as f32 * rgb.a).round() as u16;
                    pixel[3] = (a + ((255-a) * pixel[3] as u16 + 127)/255) as u8;
                }
            }
        }
        let img = image::RgbaImage::from_raw(w as u32, h as u32, data)?;
        let data = Arc::new(RenderImage::new([image::Frame::new(img)]));
        Some(Sprite { data, left, top })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_work_limits() {
        assert_eq!(quotas(Duration::from_micros(8_333), false), (12, 6));
        assert_eq!(quotas(Duration::from_micros(16_667), false), (24, 12));
        assert_eq!(quotas(Duration::from_millis(33), true), (4, 0));
        assert_eq!(quotas(Duration::from_millis(100), false), (24, 12));
    }

    #[test]
    fn match_native_baseline() {
        for (y, expected) in [(10.5,10.), (10.51,11.), (-2.5,-2.), (-2.6,-3.)] {
            assert_eq!(snap(y), expected);
        }
    }

    #[test]
    fn discard_old_layouts_before_evicting_active_lines() {
        let mut pool = Pool::new(sync_channel(1).0);
        let mut lines = vec![];
        for _ in 0..4 {
            let slot = Arc::new(OnceLock::new());
            lines.push(Arc::downgrade(&slot));
            pool.live.push_back((slot, LIMIT / 2));
        }
        lines.remove(1);
        pool.trim();
        assert_eq!(pool.bytes, LIMIT);
        assert!(lines[0].upgrade().is_none());
        assert!(lines[1..].iter().all(|l| l.upgrade().is_some()));
        drop(lines);
        pool.trim();
        assert_eq!(pool.bytes, 0);
    }
}
