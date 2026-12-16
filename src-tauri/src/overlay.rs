//! The "Media keys now go to ..." card, drawn natively in a layered window.
//!
//! Why not a web page: a web view that has been closed takes hundreds of milliseconds to start again, and it animated while it
//! was still loading. Here the card is drawn completely into memory first and only then moved, once per screen refresh.
//! While idle the thread sleeps in GetMessage and holds no bitmaps.
use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use crate::gfx::{self, Dib, Face, RRect, Rgb};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::{Dwm::DwmFlush, Gdi::*},
        Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT},
        System::{LibraryLoader::GetModuleHandleW, Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL}},
        UI::{HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI}, WindowsAndMessaging::*},
    },
};

pub struct Card {
    pub name: String,
    pub icon: Option<PathBuf>,
    pub idx: usize,
    pub total: usize,
    pub visual: bool,
    pub chime: bool,
    pub speak: bool,
}

// Sizes in device-independent pixels: the window, and the card inside it (the rest is room for its shadow and the slide).
// These are the numbers of the original page: the card is 344x82 with a 1px border, 24px from the right and 26px from the bottom.
const WIN: (f32, f32) = (560.0, 132.0);
const CARD: (f32, f32, f32, f32) = (192.0, 24.0, 344.0, 82.0);
const RADIUS: f32 = 20.0;
const TEAL: Rgb = [62.0, 230.0, 211.0];
const VIOLET: Rgb = [138.0, 123.0, 255.0];
const ROSE: Rgb = [255.0, 111.0, 174.0];

static PENDING: Mutex<Option<Card>> = Mutex::new(None);
static THREAD: OnceLock<u32> = OnceLock::new();

fn pending() -> std::sync::MutexGuard<'static, Option<Card>> { PENDING.lock().unwrap_or_else(|e| e.into_inner()) }

/// Start the (sleeping) overlay thread, so that the first switch is as quick as every later one.
pub fn init() { thread_id(); }

pub fn show(card: Card) {
    let Some(tid) = thread_id() else { return };
    *pending() = Some(card);
    unsafe { let _ = PostThreadMessageW(tid, WM_APP, WPARAM(0), LPARAM(0)); }
}

fn thread_id() -> Option<u32> {
    if let Some(t) = THREAD.get() { return Some(*t); }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("overlay".into()).spawn(move || unsafe { run(tx) }).ok()?;
    let tid = rx.recv_timeout(Duration::from_secs(5)).ok()?;
    Some(*THREAD.get_or_init(|| tid))
}

// ---------------------------------------------------------------- thread
unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }

unsafe fn create_window() -> Option<HWND> {
    let hi = GetModuleHandleW(None).ok()?;
    let class = w!("MediaKeyFunnelOverlay");
    let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hi.into(), lpszClassName: class, ..Default::default() };
    RegisterClassW(&wc);
    // click-through, always on top, never takes focus, no taskbar button
    let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    CreateWindowExW(ex, class, w!("Media Key Funnel overlay"), WS_POPUP, 0, 0, 1, 1, None, None, Some(hi.into()), None).ok()
}

unsafe fn run(ready: std::sync::mpsc::Sender<u32>) {
    let mut msg = MSG::default();
    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE); // make sure the thread has a message queue
    gfx::gdip_start();
    let window = create_window();
    // draw one card into memory and throw it away: the fonts are then already loaded for the first real one
    let warm = Card { name: "Warm up".into(), icon: None, idx: 0, total: 2, visual: true, chime: false, speak: false };
    drop(Scene::new(&warm, 1.0));
    let _ = ready.send(GetCurrentThreadId());
    let Some(h) = window else { return };
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        if msg.hwnd.0.is_null() && msg.message == WM_APP {
            let next = pending().take();
            if let Some(card) = next {
                sounds(&card);
                if card.visual { animate(h, card); }
            }
        } else {
            DispatchMessageW(&msg);
        }
    }
}

fn sounds(card: &Card) {
    if card.chime { play_chime(); }
    if card.speak { crate::speech::speak(card.name.clone(), if card.chime { 260 } else { 0 }); }
}

// ---------------------------------------------------------------- animation
/// CSS cubic-bezier(x1, y1, x2, y2) at progress `x`.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let f = |a: f32, b: f32, t: f32| 3.0 * a * t * (1.0 - t) * (1.0 - t) + 3.0 * b * t * t * (1.0 - t) + t * t * t;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..18 { let m = (lo + hi) / 2.0; if f(x1, x2, m) < x { lo = m } else { hi = m } }
    f(y1, y2, (lo + hi) / 2.0)
}

const SLIDE_IN: f32 = 360.0;
const HOLD_END: f32 = 1600.0;
const TOTAL: f32 = 2000.0;

/// (horizontal offset in card widths, opacity, remaining part of the countdown bar) at `t` ms.
fn pose(t: f32) -> (f32, f32, f32) {
    let bar = 1.0 - ((t - SLIDE_IN) / (HOLD_END - SLIDE_IN)).clamp(0.0, 1.0);
    if t < SLIDE_IN {
        let e = bezier(0.2, 0.9, 0.25, 1.0, (t / SLIDE_IN).max(0.0));
        (1.2 * (1.0 - e), e, bar)
    } else if t < HOLD_END {
        (0.0, 1.0, bar)
    } else {
        let e = bezier(0.55, 0.0, 0.9, 0.4, ((t - HOLD_END) / (TOTAL - HOLD_END)).min(1.0));
        (-0.3 * e, 1.0 - e, bar)
    }
}

unsafe fn animate(h: HWND, card: Card) {
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(mon, &mut mi);
    let (mut dx, mut dy) = (96u32, 96u32);
    let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let s = dx as f32 / 96.0;

    let Some(mut scene) = Scene::new(&card, s) else { return };
    let pos = POINT { x: mi.rcWork.right - scene.w, y: mi.rcWork.bottom - scene.h }; // bottom-right corner
    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    let mut start = Instant::now();
    let mut shown = false;
    let mut topmost = Instant::now();
    let mut msg = MSG::default();
    loop {
        let frame_start = Instant::now();
        // another switch while the card is up: swap the content, stay on screen and restart the hold
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.hwnd.0.is_null() && msg.message == WM_APP {
                let next = pending().take();
                let Some(next) = next else { continue };
                sounds(&next);
                if !next.visual { continue; }
                if let Some(fresh) = Scene::new(&next, s) {
                    scene = fresh;
                    let t = start.elapsed().as_secs_f32() * 1000.0;
                    if t > SLIDE_IN { start = Instant::now() - Duration::from_millis(SLIDE_IN as u64); }
                }
            } else {
                DispatchMessageW(&msg);
            }
        }
        let t = start.elapsed().as_secs_f32() * 1000.0;
        if t >= TOTAL { break; }
        let (offset, alpha, bar) = pose(t);
        scene.compose((offset * CARD.2 * s).round() as i32, bar);
        scene.present(h, pos, (alpha * 255.0).round() as u8);
        // stay above games that keep re-asserting their own "topmost"
        if !shown || topmost.elapsed() > Duration::from_millis(100) {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            shown = true;
            topmost = Instant::now();
        }
        // one frame per screen refresh; if the compositor does not wait for us, do not spin
        if DwmFlush().is_err() || frame_start.elapsed() < Duration::from_millis(3) { std::thread::sleep(Duration::from_millis(6)); }
    }
    let _ = ShowWindow(h, SW_HIDE);
    let _ = SetThreadPriority(GetCurrentThread(), windows::Win32::System::Threading::THREAD_PRIORITY_NORMAL);
}

// ---------------------------------------------------------------- drawing
/// Aqua -> violet -> rose, with the violet stop `mid` of the way along.
fn brand_at(t: f32, mid: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    if t < mid { gfx::lerp(TEAL, VIOLET, t / mid) } else { gfx::lerp(VIOLET, ROSE, (t - mid) / (1.0 - mid)) }
}

/// CSS `radial-gradient(rx ry at cx cy, color a0, transparent 60%)`: the opacity at a point.
fn radial(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32, a0: f32) -> f32 {
    let t = ((x - cx) / rx).hypot((y - cy) / ry);
    a0 * (1.0 - t / 0.6).clamp(0.0, 1.0)
}

/// The card with its countdown bar. The card is drawn once; the bar is drawn on top of it every frame, because the original
/// scaled the whole bar (gradient included) towards the left, so aqua, violet and rose stay visible while it shrinks.
struct Scene {
    plain: Dib,
    frame: Dib,
    w: i32,
    h: i32,
    bar: BarGeom,
}

struct BarGeom { x: f32, w: f32, col0: i32, row0: i32, cols: i32, rows: i32, clip: Vec<f32> }

impl Scene {
    fn new(card: &Card, s: f32) -> Option<Scene> {
        unsafe {
            let (w, h) = ((WIN.0 * s).round() as i32, (WIN.1 * s).round() as i32);
            let mut plain = Dib::new(w, h)?;
            let frame = Dib::new(w, h)?;
            paint(&mut plain, card, s);
            let _ = GdiFlush();
            Some(Scene { plain, frame, w, h, bar: bar_geometry(s) })
        }
    }

    /// Shift the card by `dx` pixels and show `bar` (1..0) of the countdown line.
    fn compose(&mut self, dx: i32, bar: f32) {
        let (w, h) = (self.w, self.h);
        let frame = self.frame.pixels();
        let plain = self.plain.pixels();
        frame.fill(0);
        let (from, to) = (dx.max(0), (w + dx).min(w)); // destination columns that receive something
        if from >= to { return; }
        for y in 0..h {
            let row = (y * w) as usize;
            let src = row + (from - dx) as usize;
            let n = (to - from) as usize;
            frame[row + from as usize..row + from as usize + n].copy_from_slice(&plain[src..src + n]);
        }
        let g = &self.bar;
        if bar <= 0.0 { return; }
        let len = g.w * bar;
        let right = g.x + len;
        for r in 0..g.rows {
            let j = g.row0 + r;
            for c in 0..g.cols {
                let i = g.col0 + c;
                let cover = ((i as f32 + 1.0).min(right) - (i as f32).max(g.x)).clamp(0.0, 1.0);
                if cover <= 0.0 { continue; }
                let clip = g.clip[(r * g.cols + c) as usize];
                if clip <= 0.0 { continue; }
                let t = ((i as f32 + 0.5 - g.x) / len).clamp(0.0, 1.0);
                let at = i + dx;
                if at < 0 || at >= w { continue; }
                gfx::blend(&mut frame[(j * w + at) as usize], brand_at(t, 0.5), clip * cover);
            }
        }
    }

    unsafe fn present(&self, h: HWND, pos: POINT, alpha: u8) { gfx::present(h, &self.frame, pos, alpha); }
}

/// Where the bar lives: the bottom 3px of the card's padding box, clipped to its rounded corners.
fn bar_geometry(s: f32) -> BarGeom {
    let pad = RRect::new((CARD.0 + 1.0) * s, (CARD.1 + 1.0) * s, (CARD.2 - 2.0) * s, (CARD.3 - 2.0) * s, (RADIUS - 1.0) * s);
    let bottom = pad.y + pad.h;
    let top = bottom - 3.0 * s;
    let (col0, row0) = (pad.x.floor() as i32, top.floor() as i32);
    let (cols, rows) = ((pad.x + pad.w).ceil() as i32 - col0, bottom.ceil() as i32 - row0);
    let mut clip = vec![0f32; (cols * rows) as usize];
    for r in 0..rows {
        let j = row0 + r;
        let v = (((j + 1) as f32).min(bottom) - (j as f32).max(top)).clamp(0.0, 1.0);
        for c in 0..cols {
            let i = col0 + c;
            clip[(r * cols + c) as usize] = v * pad.cov(i as f32 + 0.5, j as f32 + 0.5);
        }
    }
    BarGeom { x: pad.x, w: pad.w, col0, row0, cols, rows, clip }
}

/// Everything except the countdown bar. Mirrors the original page's CSS, value for value.
unsafe fn paint(d: &mut Dib, card: &Card, s: f32) {
    d.pixels().fill(0);
    let (cx, cy, cw, ch) = (CARD.0 * s, CARD.1 * s, CARD.2 * s, CARD.3 * s);
    let outer = RRect::new(cx, cy, cw, ch, RADIUS * s);
    // gradients are laid out against the padding box (inside the 1px border), as in CSS
    let pad = RRect::new(cx + s, cy + s, cw - 2.0 * s, ch - 2.0 * s, (RADIUS - 1.0) * s);
    let pad_down = pad.shift(0.0, s);

    // box-shadow: 0 18px 44px rgba(0,0,0,.55), 0 2px 8px rgba(0,0,0,.4)   (the last one is painted first)
    gfx::shadow(d, outer.shift(0.0, 2.0 * s), 4.0 * s, [0.0; 3], 0.40, Some(outer));
    gfx::shadow(d, outer.shift(0.0, 18.0 * s), 22.0 * s, [0.0; 3], 0.55, Some(outer));

    // background: two soft radial glows over a vertical gradient, then the border and the inset top highlight
    {
        let (x0, y0, x1, y1) = (((cx.floor() as i32) - 1).max(0), ((cy.floor() as i32) - 1).max(0), (((cx + cw).ceil() as i32) + 1).min(d.w), (((cy + ch).ceil() as i32) + 1).min(d.h));
        let w = d.w;
        let px = d.pixels();
        for j in y0..y1 {
            for i in x0..x1 {
                let (fx, fy) = (i as f32 + 0.5, j as f32 + 0.5);
                let co = outer.cov(fx, fy);
                if co <= 0.0 { continue; }
                let ci = pad.cov(fx, fy);
                let ty = ((fy - pad.y) / pad.h).clamp(0.0, 1.0);
                let mut c = gfx::lerp([23.0, 20.0, 53.0], [14.0, 12.0, 36.0], ty);                                  // #171435 -> #0e0c24
                gfx::over(&mut c, ROSE, radial(fx, fy, pad.x + pad.w, pad.y + pad.h, 0.9 * pad.w, 1.2 * pad.h, 0.18));   // 90% 120% at 100% 100%
                gfx::over(&mut c, VIOLET, radial(fx, fy, pad.x, pad.y, 1.2 * pad.w, 1.4 * pad.h, 0.34));              // 120% 140% at 0% 0%
                gfx::over(&mut c, [255.0; 3], 0.13 * (co - ci).clamp(0.0, 1.0));                                       // 1px border, white 13%
                gfx::over(&mut c, [255.0; 3], 0.08 * ci * (1.0 - pad_down.cov(fx, fy)));                               // inset 0 1px 0 white 8%
                gfx::blend(&mut px[(j * w + i) as usize], c, co);
            }
        }
    }

    // app icon: 48x48, radius 13, a 1px light ring and a violet glow underneath
    let isz = 48.0 * s;
    let (ix, iy) = ((CARD.0 + 1.0 + 16.0) * s, (CARD.1 + 1.0 + 16.0) * s);
    let ibox = RRect::new(ix, iy, isz, isz, 13.0 * s);
    gfx::shadow(d, ibox.shift(0.0, 6.0 * s), 9.0 * s, VIOLET, 0.35, Some(ibox));
    gfx::ring(d, ibox.grow(s), ibox, [255.0; 3], 0.08);
    gfx::fill_rrect(d, ibox, [255.0; 3], 0.07);

    // position dots: the active one has a faint aqua halo (box-shadow 0 0 8px)
    let n = if card.total > 1 { card.total.min(8) } else { 0 };
    let dots_x = CARD.0 + CARD.2 - 1.0 - 20.0 - 6.0;
    let dots_top = CARD.1 + 1.0 + (80.0 - (n as f32 * 11.0 - 5.0)) / 2.0;
    for i in 0..n {
        let dot = RRect::new(dots_x * s, (dots_top + i as f32 * 11.0) * s, 6.0 * s, 6.0 * s, 3.0 * s);
        if i == card.idx {
            gfx::shadow(d, dot, 4.0 * s, TEAL, 1.0, Some(dot));
            gfx::fill_rrect(d, dot, TEAL, 1.0);
        } else {
            gfx::fill_rrect(d, dot, [255.0; 3], 0.20);
        }
    }

    // icon picture through GDI+
    let (bm, g) = gfx::surface(d, s);
    let (ux, uy) = (CARD.0 + 1.0 + 16.0, CARD.1 + 1.0 + 16.0);
    let drawn = card.icon.as_ref().map(|p| gfx::draw_file_image(g, p, ux + 3.0, uy + 3.0, 42.0, 42.0)).unwrap_or(false);
    gfx::finish(bm, g);

    let tx = ux + 48.0 + 14.0;
    let right = if n > 0 { dots_x - 14.0 } else { CARD.0 + CARD.2 - 1.0 - 20.0 };
    let tw = right - tx;
    // two stacked lines (12px at 1.35, then 20px bold at 1.35 plus 2px padding), centred as a block
    let (cap_line, name_line) = (16.2f32, 27.0f32);
    let top = CARD.1 + 1.0 + (80.0 - (cap_line + name_line + 2.0)) / 2.0;
    let initial: String = card.name.chars().next().unwrap_or('?').to_uppercase().collect();

    // text through DirectWrite (grey-scale, fractional glyph positions: what the browser drew)
    let mut lines = vec![
        gfx::TextLine { text: "Media keys now go to", x: tx * s, top: top * s, line: cap_line * s, width: tw * s, size: 12.0 * s, bold: false, fill: gfx::Fill::Solid([162.0, 159.0, 203.0]) },
        gfx::TextLine { text: &card.name, x: tx * s, top: (top + cap_line) * s, line: name_line * s, width: tw * s, size: 20.0 * s, bold: true, fill: gfx::Fill::Brand { x: tx * s, w: tw * s, mid: 0.6 } },
    ];
    if !drawn { lines.push(gfx::TextLine { text: &initial, x: ux * s, top: (uy + 10.5) * s, line: 27.0 * s, width: 48.0 * s, size: 20.0 * s, bold: true, fill: gfx::Fill::Solid([238.0, 236.0, 255.0]) }); }
    if gfx::draw_lines(d, &lines) { return; }

    // fallback: GDI+ text
    let (bm, g) = gfx::surface(d, s);
    if !drawn {
        if let Some(f) = Face::new(20.0, true) {
            let b = gfx::solid(gfx::argb(255, 238, 236, 255));
            let w = f.measure(g, &initial);
            f.draw(g, &initial, ux + (48.0 - w) / 2.0, uy + (48.0 - 27.0) / 2.0, 27.0, 48.0, b);
            let _ = windows::Win32::Graphics::GdiPlus::GdipDeleteBrush(b);
        }
    }
    if let Some(f) = Face::new(12.0, false) {
        let b = gfx::solid(gfx::argb(255, 162, 159, 203));
        f.draw(g, "Media keys now go to", tx, top, cap_line, tw, b);
        let _ = windows::Win32::Graphics::GdiPlus::GdipDeleteBrush(b);
    }
    if let Some(f) = Face::new(20.0, true) {
        let b = gfx::brand_brush(tx, tw, 0.6);
        f.draw(g, &card.name, tx, top + cap_line, name_line, tw, b as *mut _);
        let _ = windows::Win32::Graphics::GdiPlus::GdipDeleteBrush(b as *mut _);
    }
    gfx::finish(bm, g);
}

// ---------------------------------------------------------------- chime
/// Two soft notes, synthesized once: a small WAV file kept in memory.
fn chime_wav() -> &'static [u8] {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    WAV.get_or_init(|| {
        const RATE: u32 = 44_100;
        let n = (RATE as f32 * 0.36) as usize;
        let mut pcm = vec![0f32; n];
        for (freq, delay) in [(659.25f32, 0.0f32), (880.0, 0.09)] {
            for (i, v) in pcm.iter_mut().enumerate() {
                let t = i as f32 / RATE as f32 - delay;
                if !(0.0..0.26).contains(&t) { continue; }
                let gain = if t < 0.015 { 0.1 * t / 0.015 } else { 0.1 * (0.001f32).powf(((t - 0.015) / 0.225).min(1.0)) };
                *v += gain * (std::f32::consts::TAU * freq * t).sin();
            }
        }
        let data = (n * 2) as u32;
        let mut out = Vec::with_capacity(44 + n * 2);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        for v in [16u32.to_le_bytes().to_vec(), 1u16.to_le_bytes().to_vec(), 1u16.to_le_bytes().to_vec(), RATE.to_le_bytes().to_vec(), (RATE * 2).to_le_bytes().to_vec(), 2u16.to_le_bytes().to_vec(), 16u16.to_le_bytes().to_vec()] {
            out.extend_from_slice(&v);
        }
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data.to_le_bytes());
        for v in pcm { out.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); }
        out
    })
}

fn play_chime() {
    unsafe { let _ = PlaySoundW(PCWSTR(chime_wav().as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT); }
}
