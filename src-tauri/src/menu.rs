//! The tray icon's right-click menu, drawn by the program itself.
//!
//! The plain Windows menu cannot show a coloured icon in front of a radio button, a round selection mark, rounded corners or the
//! spacing of a modern menu, so this one is a small window of its own: dark body, rounded corners, soft shadow, the app icons in
//! colour. It is built from the current settings every time it opens, so it can never disagree with the settings page.
//! It lives on its own short-lived thread and holds no memory while closed.
use crate::{
    app::*,
    config, gfx::{self, Dib, RRect, Rgb}, native, tray,
};
use std::{
    path::PathBuf,
    ptr::null_mut,
    sync::{atomic::{AtomicBool, Ordering::SeqCst}, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::{Gdi::*, GdiPlus::*},
        System::{LibraryLoader::GetModuleHandleW, Threading::{AttachThreadInput, GetCurrentThreadId}},
        UI::{
            HiDpi::{GetDpiForMonitor, SystemParametersInfoForDpi, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
            WindowsAndMessaging::*,
        },
    },
};

const TRAY_ON: &[u8] = include_bytes!("../icons/tray-on.png");

// ---------------------------------------------------------------- look (device-independent pixels, measured from the original menu)
const PAD_V: f32 = 12.0;          // space above the first and below the last row
const ROW_H: f32 = 28.0;
const SEP_H: f32 = 17.0;          // 8 above the line, the line, 8 below
const MARK_X: f32 = 27.0;         // centre of the radio buttons and check marks
const TEXT_X: f32 = 49.0;         // text of plain rows, and the icon of app rows
const APP_TEXT_X: f32 = 76.0;     // text of app rows
const ICON: f32 = 16.0;
const RIGHT_PAD: f32 = 26.0;
const MIN_W: f32 = 204.0;
const RADIUS: f32 = 8.0;
const MARGIN: f32 = 34.0;         // room around the menu for its shadow

const BODY: Rgb = [31.0, 31.0, 31.0];
const TEXT: u32 = gfx::argb(255, 227, 227, 227);
const TEXT_OFF: u32 = gfx::argb(255, 112, 112, 112);
const MUTED: u32 = gfx::argb(255, 154, 160, 166);
const MARK: u32 = gfx::argb(255, 169, 169, 170);
const RADIO_OFF: Rgb = [142.0, 145.0, 143.0];
const RADIO_ON: Rgb = [168.0, 199.0, 250.0];

#[derive(Clone, Copy, PartialEq)]
enum Kind { Header, Label, Radio, Check, Plain, Sep }

struct Row {
    kind: Kind,
    id: String,
    text: String,
    suffix: &'static str,      // shown dimmer after the text ("not running")
    checked: bool,
    enabled: bool,
    icon: Option<PathBuf>,
    top: f32,
    h: f32,
}

impl Row {
    fn new(kind: Kind, id: &str, text: &str) -> Row {
        Row { kind, id: id.into(), text: text.into(), suffix: "", checked: false, enabled: true, icon: None, top: 0.0, h: if kind == Kind::Sep { SEP_H } else { ROW_H } }
    }
    fn pickable(&self) -> bool { self.enabled && matches!(self.kind, Kind::Header | Kind::Radio | Kind::Check | Kind::Plain) }
    fn text_x(&self) -> f32 { if self.kind == Kind::Radio { APP_TEXT_X } else { TEXT_X } }
}

/// The rows, in the order of the settings page (minus "only cycle between running apps" and "hide to tray upon launch").
fn build_rows() -> Vec<Row> {
    let (targets, active, enabled, overlay, sound, speak, autostart, running, has_icon) = {
        let s = st();
        let has_icon: Vec<bool> = s.cfg.targets.iter().map(|t| s.icon_rev.contains_key(&t.id)).collect();
        (s.cfg.targets.clone(), s.cfg.active_id.clone(), s.cfg.enabled, s.cfg.overlay, s.cfg.sound, s.cfg.speak, s.autostart_on, s.running.clone(), has_icon)
    };
    let mut rows = vec![Row::new(Kind::Header, "open", "Media Key Funnel"), Row::new(Kind::Sep, "", "")];
    rows.push(Row::new(Kind::Label, "", if targets.is_empty() { "No apps yet — add one in the window" } else { "Send media keys to" }));
    for (i, t) in targets.iter().enumerate() {
        let mut r = Row::new(Kind::Radio, &format!("target:{}", t.id), &t.name);
        r.checked = Some(&t.id) == active.as_ref();
        if !running.contains(&t.exe) { r.suffix = "  (not running)"; }
        if has_icon[i] { r.icon = Some(config::icon_file(&t.id)); }
        rows.push(r);
    }
    rows.push(Row::new(Kind::Sep, "", ""));
    for (id, text, on, enabled_row) in [
        ("enabled", "Funnel enabled", enabled, active.is_some()),
        ("overlay", "Show overlay", overlay, true),
        ("sound", "Sound cue", sound, true),
        ("speak", "Speak app name", speak, true),
        ("autostart", "Start with Windows", autostart, true),
    ] {
        let mut r = Row::new(Kind::Check, id, text);
        r.checked = on;
        r.enabled = enabled_row;
        rows.push(r);
    }
    rows.push(Row::new(Kind::Plain, "log", "Open diagnostics log"));
    rows.push(Row::new(Kind::Sep, "", ""));
    rows.push(Row::new(Kind::Plain, "quit", "Quit"));
    let mut y = PAD_V;
    for r in &mut rows { r.top = y; y += r.h; }
    rows
}

/// The text of the menu is drawn by GDI with the system's own menu font, in ClearType: the same crisp, hinted text Windows draws in
/// its menus (and the old Electron menu showed). That is possible because the menu body is opaque.
struct Fonts { reg: HFONT, bold: HFONT }

impl Fonts {
    unsafe fn new(s: f32) -> Fonts {
        let mut ncm = NONCLIENTMETRICSW { cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
        let dpi = (96.0 * s).round() as u32;
        let ok = SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, ncm.cbSize, Some(&mut ncm as *mut _ as *mut std::ffi::c_void), 0, dpi).is_ok();
        let mut lf = if ok && ncm.lfMenuFont.lfHeight != 0 { ncm.lfMenuFont } else {
            let mut f = LOGFONTW { lfHeight: -((12.0 * s).round() as i32), lfWeight: 400, ..Default::default() };
            for (i, c) in "Segoe UI".encode_utf16().enumerate() { f.lfFaceName[i] = c; }
            f
        };
        lf.lfQuality = CLEARTYPE_QUALITY;
        let reg = CreateFontIndirectW(&lf);
        lf.lfWeight = 600;
        let bold = CreateFontIndirectW(&lf);
        Fonts { reg, bold }
    }
}
impl Drop for Fonts {
    fn drop(&mut self) { unsafe { let _ = DeleteObject(self.reg.into()); let _ = DeleteObject(self.bold.into()); } }
}

/// Width in device pixels of a string in a font.
unsafe fn text_w(dc: HDC, font: HFONT, s: &str) -> i32 {
    let old = SelectObject(dc, font.into());
    let w: Vec<u16> = s.encode_utf16().collect();
    let mut sz = SIZE::default();
    let _ = GetTextExtentPoint32W(dc, &w, &mut sz);
    SelectObject(dc, old);
    sz.cx
}

/// One line of text, vertically centred in a row, cut with "..." when it does not fit. Device pixels.
unsafe fn text_out(dc: HDC, font: HFONT, s: &str, x: i32, top: i32, width: i32, height: i32, argb: u32) {
    let old = SelectObject(dc, font.into());
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, COLORREF((argb >> 16 & 255) | (argb >> 8 & 255) << 8 | (argb & 255) << 16));
    let mut w: Vec<u16> = s.encode_utf16().collect();
    let mut rc = RECT { left: x, top, right: x + width.max(1), bottom: top + height };
    DrawTextW(dc, &mut w, &mut rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
    SelectObject(dc, old);
}

struct Menu {
    rows: Vec<Row>,
    s: f32,
    w: f32,                       // menu size in dips (without the shadow margin)
    h: f32,
    base: Dib,                    // shadow, body and border: drawn once
    frame: Dib,                   // base plus the hover highlight and the rows
    pos: POINT,                   // where the window (menu + margin) sits on the screen
    hwnd: HWND,
    hover: Option<usize>,
    chosen: Option<String>,
    activated: bool,
    tracking: bool,
    born: Instant,
    fonts: Fonts,
    logo: Option<(Vec<u8>, u32, u32)>,
}

static OPEN: AtomicBool = AtomicBool::new(false);
static CLOSED_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// Open the menu at the pointer (called when the tray icon is right-clicked). Does nothing if it is already open, or was
/// closed a moment ago by the very click that arrives now (clicking the icon again closes the menu, it doesn't reopen it).
pub fn show() {
    if CLOSED_AT.lock().map(|g| g.map(|t| t.elapsed() < Duration::from_millis(250)).unwrap_or(false)).unwrap_or(false) { return; }
    if OPEN.swap(true, SeqCst) { return; }
    let spawned = std::thread::Builder::new().name("tray-menu".into()).spawn(|| {
        let chosen = unsafe { run() };
        *CLOSED_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        OPEN.store(false, SeqCst);
        if let Some(id) = chosen { tray::on_menu(&id); }
    });
    if spawned.is_err() { OPEN.store(false, SeqCst); }
}

// ---------------------------------------------------------------- window
unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Menu;
    if p.is_null() { return DefWindowProcW(h, m, wp, lp); }
    let menu = &mut *p;
    match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_ACTIVATE => {
            if (wp.0 & 0xFFFF) == 0 { if menu.activated { let _ = DestroyWindow(h); } } else { menu.activated = true; }
            return LRESULT(0);
        }
        WM_ACTIVATEAPP => { if wp.0 == 0 && menu.activated { let _ = DestroyWindow(h); } return LRESULT(0); }
        WM_MOUSEACTIVATE => return LRESULT(MA_ACTIVATE as isize),
        WM_TIMER => {
            // safety net: if Windows refused to give this window the focus, do not leave the menu hanging on screen
            if !menu.activated && menu.born.elapsed() > Duration::from_millis(900) { let _ = DestroyWindow(h); }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            if !menu.tracking {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                menu.tracking = true;
            }
            let (x, y) = ((lp.0 & 0xFFFF) as i16 as f32, ((lp.0 >> 16) & 0xFFFF) as i16 as f32);
            let hit = menu.hit(x / menu.s, y / menu.s);
            if hit != menu.hover { menu.hover = hit; menu.render(); }
            return LRESULT(0);
        }
        0x02A3 /* WM_MOUSELEAVE */ => {
            menu.tracking = false;
            if menu.hover.is_some() { menu.hover = None; menu.render(); }
            return LRESULT(0);
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = ((lp.0 & 0xFFFF) as i16 as f32, ((lp.0 >> 16) & 0xFFFF) as i16 as f32);
            if let Some(i) = menu.hit(x / menu.s, y / menu.s) {
                menu.chosen = Some(menu.rows[i].id.clone());
                let _ = DestroyWindow(h);
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            match wp.0 as u32 {
                0x1B => { let _ = DestroyWindow(h); }                                    // Esc
                0x26 => menu.step(-1),                                                   // Up
                0x28 | 0x09 => menu.step(1),                                             // Down, Tab
                0x24 => menu.jump(true),                                                 // Home
                0x23 => menu.jump(false),                                                // End
                0x0D | 0x20 => {                                                         // Enter, Space
                    if let Some(i) = menu.hover { menu.chosen = Some(menu.rows[i].id.clone()); let _ = DestroyWindow(h); }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_DESTROY => { PostQuitMessage(0); return LRESULT(0); }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}

/// Runs the menu to the end; returns the id of the row that was chosen.
unsafe fn run() -> Option<String> {
    gfx::gdip_start();
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(mon, &mut mi);
    let (mut dx, mut dy) = (96u32, 96u32);
    let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let s = dx as f32 / 96.0;

    let mut menu = Box::new(Menu::new(s)?);
    let (mw, mh) = ((menu.w * s).round() as i32, (menu.h * s).round() as i32);
    let wa = mi.rcWork;
    // above the pointer when it is on a bottom taskbar, below it on a top one; always fully on the screen
    let x = pt.x.min(wa.right - mw).max(wa.left);
    let y = (pt.y - mh).min(wa.bottom - mh).max(wa.top);
    let m = (MARGIN * s).round() as i32;
    menu.pos = POINT { x: x - m, y: y - m };

    let hi = GetModuleHandleW(None).ok()?;
    let class = w!("MediaKeyFunnelMenu");
    let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hi.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class, w!("Media Key Funnel menu"), WS_POPUP,
        menu.pos.x, menu.pos.y, menu.frame.w, menu.frame.h, None, None, Some(hi.into()), None,
    ).ok()?;
    menu.hwnd = h;
    SetWindowLongPtrW(h, GWLP_USERDATA, &mut *menu as *mut Menu as isize);
    menu.render();
    let _ = ShowWindow(h, SW_SHOW);
    // Take the focus: that is what lets a click anywhere else (or Esc) close the menu. Attaching to the current foreground
    // thread's input for a moment makes Windows allow it even when the click that opened the menu was handled a moment ago.
    let (me, fg) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), None));
    let attached = fg != 0 && fg != me && AttachThreadInput(me, fg, true).as_bool();
    let _ = SetForegroundWindow(h);
    let _ = SetFocus(Some(h));
    if attached { let _ = AttachThreadInput(me, fg, false); }
    SetTimer(Some(h), 1, 100, None);

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    SetWindowLongPtrW(h, GWLP_USERDATA, 0);
    menu.chosen.take()
}

// ---------------------------------------------------------------- the menu itself
impl Menu {
    unsafe fn new(s: f32) -> Option<Menu> {
        let rows = build_rows();
        let fonts = Fonts::new(s);
        // widest row decides the width
        let probe = Dib::new(8, 8)?;
        let mut width = MIN_W;
        for r in &rows {
            if r.text.is_empty() { continue; }
            let f = if r.kind == Kind::Header { fonts.bold } else { fonts.reg };
            let tw = text_w(probe.dc, f, &r.text) as f32 / s;
            let sw = if r.suffix.is_empty() { 0.0 } else { text_w(probe.dc, fonts.reg, r.suffix) as f32 / s };
            width = width.max(r.text_x() + tw + sw + RIGHT_PAD);
        }
        let width = width.ceil();
        let height = PAD_V * 2.0 + rows.iter().map(|r| r.h).sum::<f32>();
        let (ww, wh) = (((width + 2.0 * MARGIN) * s).round() as i32, ((height + 2.0 * MARGIN) * s).round() as i32);
        let mut base = Dib::new(ww, wh)?;
        let frame = Dib::new(ww, wh)?;

        // shadow, body, border
        let body = RRect::new(MARGIN * s, MARGIN * s, width * s, height * s, RADIUS * s);
        base.pixels().fill(0);
        gfx::shadow(&mut base, body.shift(0.0, 2.0 * s), 2.0 * s, [0.0; 3], 0.30, Some(body));
        gfx::shadow(&mut base, body.shift(0.0, 8.0 * s), 12.0 * s, [0.0; 3], 0.45, Some(body));
        gfx::fill_rrect(&mut base, body, BODY, 1.0);
        gfx::ring(&mut base, body, body.grow(-s), [255.0; 3], 0.10);
        let _ = GdiFlush();

        let logo = native::decode_png(TRAY_ON);
        Some(Menu { rows, s, w: width, h: height, base, frame, pos: POINT::default(), hwnd: HWND(null_mut()), hover: None, chosen: None, activated: false,
            tracking: false, born: Instant::now(), fonts, logo })
    }

    /// The row under a point given in dips from the window's corner.
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = (x - MARGIN, y - MARGIN);
        if x < 0.0 || x > self.w || y < 0.0 || y > self.h { return None; }
        self.rows.iter().position(|r| r.pickable() && y >= r.top && y < r.top + r.h)
    }

    fn step(&mut self, dir: i32) {
        let n = self.rows.len() as i32;
        let mut i = self.hover.map(|v| v as i32).unwrap_or(if dir > 0 { -1 } else { n });
        for _ in 0..n {
            i = (i + dir).rem_euclid(n);
            if self.rows[i as usize].pickable() { self.hover = Some(i as usize); unsafe { self.render(); } return; }
        }
    }

    fn jump(&mut self, first: bool) {
        let it: Box<dyn Iterator<Item = usize>> = if first { Box::new(0..self.rows.len()) } else { Box::new((0..self.rows.len()).rev()) };
        for i in it { if self.rows[i].pickable() { self.hover = Some(i); unsafe { self.render(); } return; } }
    }

    unsafe fn render(&mut self) {
        let s = self.s;
        {
            let (f, b) = (&mut self.frame, &mut self.base);
            f.pixels().copy_from_slice(b.pixels());
        }
        let (ox, oy) = (MARGIN, MARGIN);

        // hover highlight, separators and radio buttons: drawn straight into the bitmap, anti-aliased
        if let Some(i) = self.hover {
            let r = &self.rows[i];
            gfx::fill_rrect(&mut self.frame, RRect::new((ox + 4.0) * s, (oy + r.top + 1.0) * s, (self.w - 8.0) * s, (r.h - 2.0) * s, 4.0 * s), [255.0; 3], 0.11);
        }
        for r in &self.rows {
            match r.kind {
                Kind::Sep => {
                    let y = ((oy + r.top + 8.0) * s).round();
                    gfx::fill_rrect(&mut self.frame, RRect::new((ox + 1.0) * s, y, (self.w - 2.0) * s, s.round().max(1.0), 0.0), [255.0; 3], 0.28);
                }
                Kind::Radio => {
                    let c = RRect::new((ox + MARK_X - 6.0) * s, (oy + r.top + ROW_H / 2.0 - 6.0) * s, 12.0 * s, 12.0 * s, 6.0 * s);
                    if r.checked {
                        gfx::ring(&mut self.frame, c, c.grow(-1.6 * s), RADIO_ON, 1.0);
                        gfx::fill_rrect(&mut self.frame, RRect::new((ox + MARK_X - 3.0) * s, (oy + r.top + ROW_H / 2.0 - 3.0) * s, 6.0 * s, 6.0 * s, 3.0 * s), RADIO_ON, 1.0);
                    } else {
                        gfx::ring(&mut self.frame, c, c.grow(-1.2 * s), RADIO_OFF, 1.0);
                    }
                }
                _ => {}
            }
        }

        // text: GDI, ClearType
        let dc = self.frame.dc;
        let (px, fw) = (|v: f32| (v * s).round() as i32, self.w);
        for r in &self.rows {
            let (top, h) = (px(oy + r.top), px(ROW_H));
            let width = |x0: f32| px(fw - x0 - 8.0);
            match r.kind {
                Kind::Sep => {}
                Kind::Header => text_out(dc, self.fonts.bold, &r.text, px(ox + TEXT_X), top, width(TEXT_X), h, TEXT),
                Kind::Label => text_out(dc, self.fonts.reg, &r.text, px(ox + TEXT_X), top, width(TEXT_X), h, MUTED),
                Kind::Radio => {
                    let x = px(ox + APP_TEXT_X);
                    let name = if r.suffix.is_empty() { TEXT } else { gfx::argb(255, 190, 190, 190) };
                    text_out(dc, self.fonts.reg, &r.text, x, top, width(APP_TEXT_X), h, name);
                    if !r.suffix.is_empty() {
                        let off = text_w(dc, self.fonts.reg, &r.text);
                        text_out(dc, self.fonts.reg, r.suffix, x + off, top, width(APP_TEXT_X) - off, h, MUTED);
                    }
                }
                Kind::Check | Kind::Plain => text_out(dc, self.fonts.reg, &r.text, px(ox + TEXT_X), top, width(TEXT_X), h, if r.enabled { TEXT } else { TEXT_OFF }),
            }
        }
        let _ = GdiFlush();
        {
            // GDI does not look after the alpha byte: the whole inside of the menu is opaque, so put it back
            let w = self.frame.w;
            let (x0, x1) = (px(ox + 1.0), px(ox + self.w - 1.0));
            let (y0, y1) = (px(oy + PAD_V / 2.0), px(oy + self.h - PAD_V / 2.0));
            let pixels = self.frame.pixels();
            for y in y0..y1 { for x in x0..x1 { pixels[(y * w + x) as usize] |= 0xFF00_0000; } }
        }

        // icons and check marks, through GDI+
        let (bm, g) = gfx::surface(&mut self.frame, s);
        for r in &self.rows {
            let y = oy + r.top;
            match r.kind {
                Kind::Header => {
                    if let Some((rgba, iw, ih)) = &self.logo { gfx::draw_rgba(g, rgba, *iw, *ih, ox + MARK_X - ICON / 2.0 - 1.0, y + (ROW_H - ICON) / 2.0, ICON, ICON); }
                }
                Kind::Radio => {
                    if let Some(p) = &r.icon { gfx::draw_file_image(g, p, ox + TEXT_X, y + (ROW_H - ICON) / 2.0, ICON, ICON); }
                }
                Kind::Check => { if r.checked { draw_check(g, ox + MARK_X, y + ROW_H / 2.0, r.enabled); } }
                _ => {}
            }
        }
        gfx::finish(bm, g);
        let _ = GdiFlush();
        gfx::present(self.hwnd, &self.frame, self.pos, 255);
    }
}

/// A thin check mark centred on (cx, cy).
unsafe fn draw_check(g: *mut GpGraphics, cx: f32, cy: f32, enabled: bool) {
    let mut pen: *mut GpPen = null_mut();
    let _ = GdipCreatePen1(if enabled { MARK } else { TEXT_OFF }, 1.5, UnitWorld, &mut pen);
    let _ = GdipSetPenLineJoin(pen, LineJoinRound);
    let _ = GdipSetPenStartCap(pen, LineCapRound);
    let _ = GdipSetPenEndCap(pen, LineCapRound);
    let mut path: *mut GpPath = null_mut();
    let _ = GdipCreatePath(FillModeAlternate, &mut path);
    let _ = GdipAddPathLine(path, cx - 4.8, cy + 0.4, cx - 1.7, cy + 3.5);
    let _ = GdipAddPathLine(path, cx - 1.7, cy + 3.5, cx + 4.9, cy - 3.6);
    let _ = GdipDrawPath(g, pen, path);
    let _ = GdipDeletePath(path);
    let _ = GdipDeletePen(pen);
}

