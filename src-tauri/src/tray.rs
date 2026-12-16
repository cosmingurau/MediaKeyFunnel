//! Tray icon: left click toggles the window, right click opens the program's own menu (see menu.rs). Also the balloon notifications.
use crate::{app::*, autostart, menu, native, util::*, wm};
use std::sync::OnceLock;
use tauri::{
    image::Image,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle,
};

const TRAY_ON: &[u8] = include_bytes!("../icons/tray-on.png");
const TRAY_OFF: &[u8] = include_bytes!("../icons/tray-off.png");
const BALLOON_ICON: &[u8] = include_bytes!("../../assets/icon.png");
const ID: &str = "main";

fn image(png: &[u8]) -> Option<Image<'static>> { native::decode_png(png).map(|(rgba, w, h)| Image::new_owned(rgba, w, h)) }

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let mut b = TrayIconBuilder::with_id(ID).show_menu_on_left_click(false).show_menu_on_right_click(false)
        .on_tray_icon_event(|_tray, ev| {
            if let TrayIconEvent::Enter { .. } = ev { std::thread::spawn(wm::prewarm); }
            if let TrayIconEvent::Click { button, button_state: MouseButtonState::Up, .. } = ev {
                match button {
                    MouseButton::Left => { std::thread::spawn(wm::toggle_window); }
                    MouseButton::Right => { std::thread::spawn(|| { refresh_running(); menu::show(); }); }
                    _ => {}
                }
            }
        });
    if let Some(i) = image(TRAY_ON) { b = b.icon(i); }
    b.build(app)?;
    refresh();
    Ok(())
}

/// What the menu's rows do. The ids are the ones menu.rs gives its rows.
pub fn on_menu(id: &str) {
    if let Some(t) = id.strip_prefix("target:") { activate(t); return; }
    match id {
        "enabled" => { { let mut s = st(); s.cfg.enabled = !s.cfg.enabled; } save(); refresh(); }
        "overlay" => set_flag(|c| c.overlay = !c.overlay),
        "sound" => set_flag(|c| c.sound = !c.sound),
        "speak" => set_flag(|c| c.speak = !c.speak),
        "autostart" => { let on = !st().autostart_on; autostart::set(on); push(); }
        "open" => wm::show_window(),
        "log" => { if !log_path().exists() { log("log created"); } open_path(&log_path().to_string_lossy()); }
        "quit" => app().exit(0),
        _ => {}
    }
}

/// Icon and tooltip follow the funnel's state.
pub fn refresh() {
    let Some(tray) = app().tray_by_id(ID) else { return };
    let (on, tip) = {
        let s = st();
        match s.cfg.active() {
            Some(t) if s.cfg.enabled => (true, format!("Media Key Funnel — keys go to {}", t.name)),
            _ => (false, "Media Key Funnel — paused (keys behave normally)".to_string()),
        }
    };
    if let Some(i) = image(if on { TRAY_ON } else { TRAY_OFF }) { let _ = tray.set_icon(Some(i)); }
    let _ = tray.set_tooltip(Some(tip));
}

/// Tray icon rectangle in screen pixels: (x, y, width, height).
pub fn rect() -> Option<(i32, i32, i32, i32)> {
    use tauri::{Position, Size};
    let r = app().tray_by_id(ID)?.rect().ok().flatten()?;
    let (x, y) = match r.position { Position::Physical(p) => (p.x, p.y), Position::Logical(p) => (p.x as i32, p.y as i32) };
    let (w, h) = match r.size { Size::Physical(s) => (s.width as i32, s.height as i32), Size::Logical(s) => (s.width as i32, s.height as i32) };
    Some((x, y, w, h))
}

/// A short alert next to the tray icon. Windows 10/11 present it as a normal notification; it needs no Start Menu identity,
/// so it works the same for the installed and the portable build.
pub fn balloon(title: &str, body: &str) {
    use windows::Win32::UI::Shell::*;
    static ICON: OnceLock<isize> = OnceLock::new();
    let icon = *ICON.get_or_init(|| native::hicon_from_png(BALLOON_ICON).map(|h| h.0 as isize).unwrap_or(0));
    let Some(tray) = app().tray_by_id(ID) else { return };
    let (title, body) = (title.to_string(), body.to_string());
    let _ = tray.with_inner_tray_icon(move |t| unsafe {
        let hwnd = windows::Win32::Foundation::HWND(t.window_handle() as *mut _);
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uFlags: NIF_INFO,
            dwInfoFlags: NIIF_USER | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME | NIIF_LARGE_ICON,
            hBalloonIcon: windows::Win32::UI::WindowsAndMessaging::HICON(icon as *mut _),
            ..Default::default()
        };
        for (d, s) in nid.szInfoTitle.iter_mut().take(63).zip(title.encode_utf16()) { *d = s; }
        for (d, s) in nid.szInfo.iter_mut().take(255).zip(body.encode_utf16()) { *d = s; }
        // The tray icon's numeric id is allocated by the tray library (counting up from 1); try the first few ids.
        for id in 1..=8u32 {
            nid.uID = id;
            if Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool() { break; }
        }
    });
}

pub fn open_path(p: &str) {
    use windows::{core::{w, PCWSTR}, Win32::{UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}}};
    let f = wide(p);
    unsafe { ShellExecuteW(None, w!("open"), PCWSTR(f.as_ptr()), None, None, SW_SHOWNORMAL); }
}
