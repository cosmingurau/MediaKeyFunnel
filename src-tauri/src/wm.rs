//! Windows: the main window (created on demand, destroyed when hidden: no idle web view) and the switch overlay.
use crate::{app::*, native, overlay, taskbar, tray, util::*};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const SIZE: (f64, f64) = (388.0, 636.0);
/// A closed window is kept (not painting) this long, so reopening it is instant; after that it is destroyed and costs nothing.
const KEEP_WARM_MS: u64 = 60_000;
/// A window prepared because the pointer touched the tray icon is dropped again if it is not opened within this time.
const PREWARM_MS: u64 = 20_000;

/// Same browser flags for every web view (they share one profile, which requires identical flags): capped script memory, and no
/// hardware-media-key / media-session integration, so the page's chime can never show up as a "player" or grab the media keys.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,HardwareMediaKeyHandling,MediaSessionService \
--js-flags=--max-old-space-size=128 --autoplay-policy=no-user-gesture-required \
--enable-gpu-rasterization --ignore-gpu-blocklist";

#[derive(Clone, Copy, Debug)]
pub enum ReadyAction { Reveal, LaunchTaskbar { minimized: bool } }

pub fn main_label() -> Option<String> { st().win.clone() }
pub fn main_win() -> Option<WebviewWindow> { main_label().and_then(|l| app().get_webview_window(&l)) }
pub fn win_alive() -> bool { main_win().is_some() }
fn main_hwnd() -> Option<isize> { main_win().and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize) }

/// For the diagnostics log: what this program's own window is doing while a media key arrives.
pub fn window_state() -> &'static str {
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
    match main_hwnd() {
        None => "none",
        Some(h) => unsafe {
            if IsIconic(native::hwnd(h)).as_bool() { "minimized" } else if IsWindowVisible(native::hwnd(h)).as_bool() { "visible" } else { "hidden" }
        },
    }
}

fn base_builder<'a>(label: &str, page: &str, w: f64, h: f64) -> WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle> {
    WebviewWindowBuilder::new(app(), label, WebviewUrl::App(page.into()))
        .title("Media Key Funnel").inner_size(w, h)
        .decorations(false).transparent(true).resizable(false).shadow(false).maximizable(false)
        .additional_browser_args(BROWSER_ARGS).data_directory(webview_dir()).disable_drag_drop_handler()
}

// ---------------------------------------------------------------- geometry
fn fit_scale(a: &native::Area) -> f64 {
    let (w, h) = (a.w as f64 / a.dpi, a.h as f64 / a.dpi);
    ((h - 20.0) / SIZE.1).min((w - 20.0) / SIZE.0).clamp(0.6, 1.0)
}
fn size_px(scale: f64, dpi: f64) -> (i32, i32) { ((SIZE.0 * scale * dpi).round() as i32, (SIZE.1 * scale * dpi).round() as i32) }

fn set_zoom(w: &WebviewWindow, scale: f64) {
    let _ = w.with_webview(move |wv| unsafe { let _ = wv.controller().SetZoomFactor(scale); });
}

/// When this program last moved the window itself (so that the resulting move event is not taken for the person dragging it).
static PLACED_AT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
static MOVE_GEN: AtomicU64 = AtomicU64::new(0);

fn move_to(h: isize, x: i32, y: i32, w: i32, hh: i32) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    *lock(&PLACED_AT) = Some(Instant::now());
    // position first (a move across monitors may change the DPI), then the full rectangle for the DPI it ended up in
    unsafe {
        let _ = SetWindowPos(native::hwnd(h), None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = SetWindowPos(native::hwnd(h), None, x, y, w, hh, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Small screens (e.g. a 1366x768 laptop at 125-150% scaling): zoom the page down so the whole window fits the work area.
fn apply_scale(w: &WebviewWindow, a: &native::Area) {
    let sc = fit_scale(a);
    st().scale = sc;
    set_zoom(w, sc);
}

/// Where the window opens: where the person last left it, otherwise always the same corner of the screen, as far from the taskbar
/// as from the screen's edge (no matter how the window was opened: tray icon click or tray menu).
pub fn place_window() {
    let (Some(w), Some(h)) = (main_win(), main_hwnd()) else { return };
    let tb = tray::rect();
    let known = tb.map(|r| r.2 > 0 && r.3 > 0).unwrap_or(false);   // right after sign-in the taskbar may not have given the tray icon a position yet
    let saved = st().cfg.window_pos;
    let wa = match (saved, known, tb) {
        (Some((sx, sy)), _, _) => native::work_area_at(sx + 40, sy + 40),
        (None, true, Some(r)) => native::work_area_at(r.0, r.1),
        _ => native::primary_work_area(),
    };
    apply_scale(&w, &wa);
    let (pw, ph) = size_px(st().scale, wa.dpi);
    let gap = (10.0 * wa.dpi) as i32;
    let (x, y) = match saved {
        Some((sx, sy)) => (sx.min(wa.x + wa.w - pw).max(wa.x), sy.min(wa.y + wa.h - ph).max(wa.y)),
        None => {
            let bottom = match (known, tb) { (true, Some(r)) => r.1 > wa.y + wa.h / 2, _ => true };   // taskbar at the bottom, or at the top
            (wa.x + wa.w - pw - gap, if bottom { wa.y + wa.h - ph - gap } else { wa.y + gap })
        }
    };
    move_to(h, x, y.max(wa.y), pw, ph);
}

/// The person dragged the window: remember where, for the next openings.
fn remember_position() {
    let (Some(w), Some(h)) = (main_win(), main_hwnd()) else { return };
    if !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false) { return; }
    let Some(r) = native::window_rect(h) else { return };
    if st().cfg.window_pos == Some((r.left, r.top)) { return; }
    st().cfg.window_pos = Some((r.left, r.top));
    save();
    log(&format!("window: position saved ({}, {})", r.left, r.top));
}

/// The window has one fixed size (scaled down only when the screen is too small). If Windows ever changes it
/// (display scaling settling after sign-in, a restore), put it back.
pub fn fix_size() {
    let (Some(_), Some(h)) = (main_win(), main_hwnd()) else { return };
    let Some(r) = native::window_rect(h) else { return };
    if unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(native::hwnd(h)).as_bool() } { return; }
    let (cw, ch) = (r.right - r.left, r.bottom - r.top);
    let (ww, wh) = size_px(st().scale, native::window_dpi(h));
    if (cw - ww).abs() <= 4 && (ch - wh).abs() <= 4 { return; }
    // Safety net: if Windows keeps undoing the correction, stop after a few tries instead of fighting it (and hogging the window thread).
    {
        static TRIES: std::sync::Mutex<Option<(Instant, u32)>> = std::sync::Mutex::new(None);
        let mut g = lock(&TRIES);
        let now = Instant::now();
        let cur = *g;
        match cur {
            Some((t, n)) if now.duration_since(t) < Duration::from_secs(3) => { if n >= 4 { return; } *g = Some((t, n + 1)); }
            _ => *g = Some((now, 1)),
        }
    }
    log(&format!("window size {cw}x{ch} -> {ww}x{wh}"));
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe { let _ = SetWindowPos(native::hwnd(h), None, 0, 0, ww, wh, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE); }
    if !st().taskbar_mode { place_window(); }
}

fn keep_on_screen() {
    let Some(h) = main_hwnd() else { return };
    let Some(r) = native::window_rect(h) else { return };
    let wa = native::work_area_of_window(h);
    let (w, hh) = (r.right - r.left, r.bottom - r.top);
    let x = r.left.min(wa.x + wa.w - w).max(wa.x);
    let y = r.top.min(wa.y + wa.h - hh).max(wa.y);
    if (x, y) != (r.left, r.top) { move_to(h, x, y, w, hh); }
}

/// Display changes (driver reset, scaling, monitors): re-check size and repaint. Called from the window's message handler.
pub fn on_display_changed() {
    let gen = { let mut s = st(); s.display_gen += 1; s.display_gen };
    after(700, move || {
        if st().display_gen != gen { return; }
        let (Some(w), Some(h)) = (main_win(), main_hwnd()) else { return };
        let minimized = w.is_minimized().unwrap_or(false);
        if !minimized {
            if st().taskbar_mode { let wa = native::work_area_of_window(h); apply_scale(&w, &wa); keep_on_screen(); }
            else if w.is_visible().unwrap_or(false) { place_window(); }
        }
        fix_size();
        unsafe { use windows::Win32::Graphics::Gdi::*; let _ = RedrawWindow(Some(native::hwnd(h)), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW); }
    });
}

// ---------------------------------------------------------------- main window
fn create_main_window(in_taskbar: bool, quiet_visible: bool, focus: bool) -> Option<WebviewWindow> {
    let label = { let mut s = st(); s.win_seq += 1; format!("main{}", s.win_seq) };
    let sc = st().scale;
    let b = base_builder(&label, "index.html", SIZE.0 * sc, SIZE.1 * sc)
        .skip_taskbar(!in_taskbar).visible(quiet_visible).focused(focus);
    let w = match b.build() {
        Ok(w) => w,
        Err(e) => { log(&format!("could not create the window: {e}")); return None; }
    };
    { let mut s = st(); s.win = Some(label); s.page_ok = false; s.unused = None; s.thumb_disabled = None; s.last_pushed.clear(); }
    taskbar::attach(&w);
    watch_process_failures(&w);
    act_like_an_app(&w);
    Some(w)
}

/// Stop (or resume) painting a window that stays alive while hidden.
fn set_painting(w: &WebviewWindow, on: bool) {
    let _ = w.with_webview(move |wv| unsafe { let _ = wv.controller().SetIsVisible(on); });
}

/// Claims the right to create the main window; false if another thread is doing so right now. (A flag rather than a lock
/// held during creation: creation needs the main thread, which may itself be the one asking.)
fn claim_creation() -> bool { !std::mem::replace(&mut st().creating, true) }

pub fn show_window() {
    refresh_running();
    {
        // being created right now (usually by the tray-icon pointer): it opens as soon as it has painted
        let mut s = st();
        if s.creating { s.on_ready = Some(ReadyAction::Reveal); return; }
    }
    if win_alive() {
        // still loading (just prepared): show it as soon as the page has painted, never before
        if st().page_ok { reveal(); } else { st().on_ready = Some(ReadyAction::Reveal); }
        return;
    }
    if !claim_creation() { st().on_ready = Some(ReadyAction::Reveal); return; }
    st().on_ready = Some(ReadyAction::Reveal);
    create_main_window(false, false, true);
    st().creating = false;
}

/// The pointer is on the tray icon, so a click is likely: load the window now, unseen, and the click opens it at once.
pub fn prewarm() {
    if win_alive() || !claim_creation() { return; }
    st().on_ready = None;
    let created = create_main_window(false, false, false).is_some();
    let label = {
        let mut s = st();
        s.creating = false;
        // clicked while it was being created: it is wanted, so it must not be discarded
        if !created || s.on_ready.is_some() { return; }
        s.unused = s.win.clone();
        s.unused.clone()
    };
    let Some(label) = label else { return };
    after(PREWARM_MS, move || {
        if st().unused.as_deref() != Some(label.as_str()) { return; }   // it was opened in the meantime
        let Some(w) = main_win() else { return };
        if w.label() != label || w.is_visible().unwrap_or(false) { return; }
        st().win = None;
        let _ = w.destroy();
    });
}

/// When the window last came up. A "lost focus" arriving right after is the taskbar settling down after the click, not the
/// user clicking elsewhere.
static REVEALED_AT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
const SETTLE_MS: u64 = 450;

pub fn reveal() {
    let Some(w) = main_win() else { return };
    let pending = PENDING_HIDE.swap(false, SeqCst);        // opened again while it was being put away
    let _ = w.set_ignore_cursor_events(false);
    let was_up = w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false);
    if w.is_minimized().unwrap_or(false) { let _ = w.unminimize(); }
    st().unused = None;
    set_painting(&w, true);
    if was_up && !pending {
        // already on screen (a second request for the same opening): just bring it to the front; replaying the opening
        // animation would look like the window closing and opening again
        log("window: already open, brought to front");
        let _ = w.set_focus();
        return;
    }
    if !st().taskbar_mode { place_window(); }          // in taskbar mode the window stays where the user left it
    *lock(&REVEALED_AT) = Some(Instant::now());
    log("window: opened");
    let _ = w.show();
    let _ = w.set_focus();
    if main_label().is_some() {
        let _ = app().emit("state", state_json());
        let _ = app().emit("shown", ());
    }
}

/// Taskbar mode: the window gets a taskbar button (plus preview media buttons) and no longer hides when it loses focus.
pub fn enter_taskbar_mode() {
    st().taskbar_mode = true;
    if let Some(w) = main_win() { let _ = w.set_skip_taskbar(false); ensure_thumb_buttons(); }
}

/// The window is born with its taskbar button: nothing to toggle. A quiet start (e.g. with Windows) begins minimised.
pub fn launch_in_taskbar(minimized: bool) {
    st().taskbar_mode = true;
    st().on_ready = Some(ReadyAction::LaunchTaskbar { minimized });
    // A quiet start is created visible but inactive (it must not steal focus at sign-in); it is transparent until the page has painted.
    if create_main_window(true, minimized, !minimized).is_some() && minimized { place_window(); }
}

/// Called by the page once its listeners are in place (the equivalent of "ready to show").
pub fn page_ready() {
    // Nobody asked for it yet: tell the page to wait invisible (so the opening fades in from nothing). Done before the page counts as
    // ready, so that an opening requested at the same moment is always sent after this, never before it.
    // (The page itself starts in the invisible state, so a window that is about to open never shows an unfinished first frame.
    // Only a page that reloaded inside a window that is already on screen, or a quiet minimised start, must be made visible again.)
    let up = main_win().map(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)).unwrap_or(false);   // before the lock: main_win() takes it too
    let action = {
        let mut s = st();
        let a = s.on_ready.take();
        let waits = match &a { None => !up, Some(ReadyAction::Reveal) => true, Some(ReadyAction::LaunchTaskbar { minimized }) => !*minimized };
        let _ = app().emit(if waits { "hidden" } else { "shown" }, ());
        s.page_ok = true;
        a
    };
    if let Some(w) = main_win() { set_zoom(&w, st().scale); }
    match action {
        Some(ReadyAction::Reveal) => reveal(),
        Some(ReadyAction::LaunchTaskbar { minimized }) => {
            place_window();
            if !minimized { reveal(); }
            else {
                // Let it paint once before minimising: a window minimised before its first frame has no taskbar preview
                // and comes back at the wrong size.
                after(700, || { if let Some(w) = main_win() { let _ = w.minimize(); } });
            }
            ensure_thumb_buttons();
        }
        None => {
            // prepared but not asked for yet: let it paint its first frame (invisible), then stop painting until it is opened
            after(600, || {
                if st().unused.is_some() { if let Some(w) = main_win() { if !w.is_visible().unwrap_or(false) { set_painting(&w, false); } } }
            });
        }
    }
}

/// How long the page gets to paint its "waiting" (invisible) state before the window is put away. A window hidden at once keeps
/// showing its last picture to the compositor, and that stale picture flashes on the next opening.
const HIDE_LAG_MS: u64 = 130;
static PENDING_HIDE: AtomicBool = AtomicBool::new(false);

pub fn hide_window() {
    let Some(w) = main_win() else { return };
    let label = w.label().to_string();
    let when = Instant::now();
    st().last_hide = Some(when);
    PENDING_HIDE.store(true, SeqCst);
    let _ = app().emit("hidden", ());                 // the page empties itself first...
    let _ = w.set_ignore_cursor_events(true);         // ...so for this moment the invisible window must not catch clicks
    after(HIDE_LAG_MS, move || {
        let Some(w) = main_win() else { return };
        if w.label() != label || st().last_hide != Some(when) { return; }     // a newer hide or an opening took over
        if !PENDING_HIDE.swap(false, SeqCst) { return; }
        let _ = w.hide();
        after(300, move || {
            let Some(w) = main_win() else { return };
            if w.label() != label || st().last_hide != Some(when) || st().taskbar_mode || w.is_visible().unwrap_or(false) { return; }
            set_painting(&w, false);
            after(KEEP_WARM_MS, move || {
                let Some(w) = main_win() else { return };
                // reopened (and maybe closed again) since: a newer timer owns it
                if w.label() != label || st().last_hide != Some(when) || st().taskbar_mode || w.is_minimized().unwrap_or(false) || w.is_visible().unwrap_or(false) { return; }
                st().win = None;
                let _ = w.destroy();
            });
        });
    });
}

/// Leaves taskbar mode: back to the tray-only, hide-on-blur behaviour.
pub fn hide_to_tray() {
    st().taskbar_mode = false;
    if let Some(w) = main_win() { let _ = w.set_skip_taskbar(true); }
    hide_window();
}

pub fn toggle_window() {
    // one tray click is one toggle: a second request within a moment (a repeated event, a shaky double click) is dropped
    {
        static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
        let mut g = lock(&LAST);
        let now = Instant::now();
        if g.map(|t| now.duration_since(t) < Duration::from_millis(350)).unwrap_or(false) { log("tray click ignored: too soon after the previous one"); return; }
        *g = Some(now);
    }
    // a window that closed because the click itself took the focus (press on the tray icon) must stay closed when the button comes up
    let just_hid = || st().last_hide.map(|t| t.elapsed() < Duration::from_millis(450)).unwrap_or(false);
    let Some(w) = main_win() else {
        if !just_hid() { show_window(); }
        return;
    };
    if w.is_minimized().unwrap_or(false) { show_window(); }
    else if w.is_visible().unwrap_or(false) { hide_to_tray(); }
    else if !just_hid() { show_window(); }
}

/// The focus slipped away right after the window opened (the taskbar was still handling the click). Take it back; if Windows
/// really has moved on to another program, hide the window once things have settled, like any other loss of focus.
fn retake_focus() {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    log("window: focus lost while opening, taking it back");
    after(40, || { if let Some(w) = main_win() { let _ = w.set_focus(); } });
    after(SETTLE_MS + 150, || {
        let (Some(w), Some(h)) = (main_win(), main_hwnd()) else { return };
        let ours = unsafe { GetForegroundWindow() } == native::hwnd(h);
        let (modal, tbm) = { let s = st(); (s.modal_open, s.taskbar_mode) };
        if !ours && !modal && !tbm && w.is_visible().unwrap_or(false) { log("window: hidden (another program has the focus)"); hide_window(); }
    });
}

pub fn on_main_event(w: &tauri::Window, e: &tauri::WindowEvent) {
    use tauri::WindowEvent::*;
    match e {
        Focused(false) => {
            let (current, modal, tbm) = { let s = st(); (s.win.as_deref() == Some(w.label()), s.modal_open, s.taskbar_mode) };
            if current && !modal && !tbm && w.is_visible().unwrap_or(false) {
                let settling = lock(&REVEALED_AT).map(|t| t.elapsed() < Duration::from_millis(SETTLE_MS)).unwrap_or(false);
                if settling { std::thread::spawn(retake_focus); } else { log("window: hidden (it lost the focus)"); std::thread::spawn(hide_window); }
            }
        }
        Resized(_) => { if st().win.as_deref() == Some(w.label()) { std::thread::spawn(fix_size); } }
        Moved(_) => {
            // a move that this program did not make is the person dragging the window: remember the spot once they let go
            let current = st().win.as_deref() == Some(w.label());
            let ours = lock(&PLACED_AT).map(|t| t.elapsed() < Duration::from_millis(700)).unwrap_or(false);
            if current && !ours && w.is_visible().unwrap_or(false) {
                let gen = MOVE_GEN.fetch_add(1, SeqCst) + 1;
                after(600, move || { if MOVE_GEN.load(SeqCst) == gen { remember_position(); } });
            }
        }
        Destroyed => {
            let was_current = { let mut s = st(); if s.win.as_deref() == Some(w.label()) { s.win = None; s.taskbar_mode = false; true } else { false } };
            if was_current {
                let rec = std::mem::take(&mut st().recording_hotkey);
                if rec { let hk = st().cfg.hotkey.clone(); let _ = register_cycle(&hk); }
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- taskbar preview buttons
pub fn apply_thumb_buttons(force: bool) {
    let Some(h) = main_hwnd() else { return };
    let disabled = st().cfg.active().is_none();
    {
        let mut s = st();
        if !force && s.thumb_disabled == Some(disabled) { return; }
        s.thumb_disabled = Some(disabled);
    }
    let _ = app().run_on_main_thread(move || {
        let ok = taskbar::set_buttons(h, disabled);
        log(&format!("taskbar buttons: {}{}", if ok { "set" } else { "refused" }, if disabled { " (disabled, no app chosen)" } else { "" }));
    });
}

/// Windows can silently ignore the buttons until the taskbar button is fully there, so they are applied right away and again shortly after.
pub fn ensure_thumb_buttons() {
    apply_thumb_buttons(true);
    for ms in [400, 1500] { after(ms, || { if win_alive() && st().taskbar_mode { apply_thumb_buttons(true); } }); }
}

// ---------------------------------------------------------------- overlay
pub fn show_overlay(t: &crate::config::Target, idx: usize, total: usize, force: bool) {
    let nstate = native::notify_state();
    let exclusive = nstate == 3;                           // exclusive fullscreen: no window can be drawn over the game
    let (visual, chime, speak, icon) = {
        let s = st();
        (force || s.cfg.overlay, s.cfg.sound || (exclusive && !force), s.cfg.speak, s.icon_rev.contains_key(&t.id).then(|| crate::config::icon_file(&t.id)))
    };
    log(&format!("overlay: notifyState={nstate}{} visual={visual} chime={chime} speak={speak}", if exclusive { " (exclusive fullscreen)" } else { "" }));
    if !visual && !chime && !speak { return; }
    overlay::show(overlay::Card { name: t.name.clone(), icon, idx, total, visual, chime, speak });
}

/// The window shows a web page, but it must behave like a program, not like a browser tab: no right-click menu (Back, Reload,
/// Save as, Inspect...), no browser shortcuts (F5, Ctrl+R, Ctrl+P, Ctrl+F, Ctrl+U, F12...), no zoom by wheel or pinch, no swipe
/// navigation, no autofill, no status bar. The page also cancels the context-menu event itself (ui/app.js), as a second line.
fn act_like_an_app(w: &WebviewWindow) {
    let _ = w.with_webview(|wv| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::*;
        use windows::core::Interface;
        let Ok(core) = wv.controller().CoreWebView2() else { return };
        let Ok(s) = core.Settings() else { return };
        let _ = s.SetAreDefaultContextMenusEnabled(false);
        let _ = s.SetAreDefaultScriptDialogsEnabled(false);
        let _ = s.SetIsStatusBarEnabled(false);
        let _ = s.SetIsZoomControlEnabled(false);
        let _ = s.SetIsBuiltInErrorPageEnabled(false);
        if !cfg!(debug_assertions) { let _ = s.SetAreDevToolsEnabled(false); }
        if let Ok(s3) = s.cast::<ICoreWebView2Settings3>() { let _ = s3.SetAreBrowserAcceleratorKeysEnabled(false); }
        if let Ok(s4) = s.cast::<ICoreWebView2Settings4>() { let _ = s4.SetIsGeneralAutofillEnabled(false); let _ = s4.SetIsPasswordAutosaveEnabled(false); }
        if let Ok(s5) = s.cast::<ICoreWebView2Settings5>() { let _ = s5.SetIsPinchZoomEnabled(false); }
        if let Ok(s6) = s.cast::<ICoreWebView2Settings6>() { let _ = s6.SetIsSwipeNavigationEnabled(false); }
    });
}

fn watch_process_failures(w: &WebviewWindow) {
    let _ = w.with_webview(|wv| unsafe {
        use webview2_com::{Microsoft::Web::WebView2::Win32::*, ProcessFailedEventHandler};
        let Ok(core) = wv.controller().CoreWebView2() else { return };
        let handler = ProcessFailedEventHandler::create(Box::new(|_, args| {
            let Some(a) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if a.ProcessFailedKind(&mut kind).is_ok() {
                match kind {
                    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => reload_pages("browser process exited", true),
                    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
                    | COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED | COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => reload_pages("render/GPU process exited", false),
                    _ => {}
                }
            }
            Ok(())
        }));
        let mut token = Default::default();
        let _ = core.add_ProcessFailed(&handler, &mut token);
    });
}

/// After a display-driver reset the web view's GPU process restarts and a page may stay blank: reload what is open.
pub fn reload_pages(reason: &str, browser_gone: bool) {
    static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    { let mut l = lock(&LAST); if l.map(|t| t.elapsed() < Duration::from_secs(5)).unwrap_or(false) { return; } *l = Some(Instant::now()); }
    log(&format!("web view process problem ({reason}): refreshing windows"));
    after(800, move || {
        if browser_gone {
            // the web view itself is gone: drop the window, the next click on the tray icon builds a fresh one
            if let Some(w) = main_win() { st().win = None; let _ = w.destroy(); }
        } else if let Some(w) = main_win() { let _ = w.reload(); }
    });
}
