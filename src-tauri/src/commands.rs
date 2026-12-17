//! Commands the pages can call.
use crate::{app::*, autostart, config::Target, native, tray, update, util::*, wm};
use base64::Engine;
use serde_json::{json, Value};
use tauri::WebviewWindow;

fn b36(mut n: u128) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 { return "0".into(); }
    let mut v = vec![];
    while n > 0 { v.push(D[(n % 36) as usize]); n /= 36; }
    v.reverse();
    String::from_utf8(v).unwrap_or_default()
}

#[tauri::command(async)]
pub fn state_get() -> Value { refresh_running(); state_json() }

#[tauri::command(async)]
pub fn active_set(id: String) { activate(&id); }

#[tauri::command(async)]
pub fn key_send(id: String) { press_key(&id); }

#[tauri::command(async)]
pub fn enabled_set(v: bool) { { st().cfg.enabled = v; } save(); apply_then_push(); }

fn apply_then_push() { apply_shortcuts_blocking(); push(); }

#[tauri::command(async)]
pub fn autostart_set(v: bool) { autostart::set(v); push(); }

#[tauri::command(async)]
pub fn apps_list() -> Vec<Value> {
    let have: Vec<String> = st().cfg.targets.iter().map(|t| t.exe.clone()).collect();
    native::list_apps().into_iter()
        .filter(|a| { let exe = std::path::Path::new(&a.path).file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default(); !have.contains(&exe) })
        .map(|a| {
            let file = std::path::Path::new(&a.path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
            let icon = native::file_icon_png(&a.path).map(|p| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(p))).unwrap_or_default();
            json!({ "path": a.path, "name": prettify(&file), "title": a.title, "icon": icon })
        }).collect()
}

#[tauri::command(async)]
pub fn apps_add(a: Value) {
    let Some(path) = a.get("path").and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_string) else { return };
    let file = std::path::Path::new(&path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    let exe = file.to_lowercase();
    if st().cfg.targets.iter().any(|t| t.exe == exe) { return; }
    let id = format!("{}{}", b36(now_ms()), b36(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as u128 % 46_656).unwrap_or(0)));
    fetch_icon(&id, &path);
    {
        let mut s = st();
        s.cfg.targets.push(Target::new(id.clone(), prettify(&file), exe, path));
        if s.cfg.active_id.is_none() { s.cfg.active_id = Some(id); }
    }
    save(); refresh_running(); apply_then_push();
}

#[tauri::command(async)]
pub fn apps_browse() -> Option<String> {
    st().modal_open = true;
    let parent = wm::main_win().and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize).unwrap_or(0);
    let r = std::thread::spawn(move || unsafe { pick_exe(parent) }).join().ok().flatten();
    st().modal_open = false;
    if let Some(w) = wm::main_win() { let _ = w.set_focus(); }
    r
}

unsafe fn pick_exe(parent: isize) -> Option<String> {
    use windows::{
        core::w,
        Win32::{
            System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
            UI::Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH},
        },
    };
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    let _ = dlg.SetTitle(w!("Choose an app"));
    let _ = dlg.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Applications"), pszSpec: w!("*.exe") }]);
    if let Ok(o) = dlg.GetOptions() { let _ = dlg.SetOptions(o | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST); }
    dlg.Show(if parent != 0 { Some(native::hwnd(parent)) } else { None }).ok()?;      // an error here just means "cancelled"
    let item = dlg.GetResult().ok()?;
    let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

#[tauri::command(async)]
pub fn apps_remove(id: String) {
    {
        let mut s = st();
        s.cfg.targets.retain(|t| t.id != id);
        s.icon_rev.remove(&id);
        if s.cfg.active_id.as_deref() == Some(id.as_str()) { s.cfg.active_id = s.cfg.targets.first().map(|t| t.id.clone()); }
    }
    let _ = std::fs::remove_file(crate::config::icon_file(&id));
    save(); apply_then_push();
}

#[tauri::command(async)]
pub fn win_hide() { wm::hide_to_tray(); }

#[tauri::command(async)]
pub fn win_minimize() {
    if wm::win_alive() { wm::enter_taskbar_mode(); if let Some(w) = wm::main_win() { let _ = w.minimize(); } }
}

#[tauri::command(async)]
pub fn win_drag(window: WebviewWindow) { let _ = window.start_dragging(); }

// ---- hotkey
#[tauri::command(async)]
pub fn hotkey_record(on: bool) {
    if on {
        let reg = { let mut s = st(); s.recording_hotkey = true; std::mem::take(&mut s.cycle_registered) };
        if reg { crate::hotkeys::unregister(CYCLE_ID); }
    } else {
        st().recording_hotkey = false;
        let hk = st().cfg.hotkey.clone();
        let ok = register_cycle(&hk).is_ok();
        st().hotkey_error = if ok { String::new() } else { HOTKEY_IN_USE.into() };
        if !ok { retry_cycle_until_free(); }
        push();
    }
}

fn set_hotkey(accel: &str) -> Value {
    st().recording_hotkey = false;
    let valid = accel.len() <= 60 && !accel.is_empty() && accel.chars().all(|c| c.is_ascii_alphanumeric() || "_+-.,/;'[]\\`=".contains(c));
    if !valid {
        let hk = st().cfg.hotkey.clone();
        let _ = register_cycle(&hk);
        return json!({ "ok": false, "error": "That shortcut isn’t valid." });
    }
    let r = register_cycle(accel);
    match &r {
        Ok(()) => { { let mut s = st(); s.cfg.hotkey = accel.to_string(); s.hotkey_error.clear(); } save(); log(&format!("hotkey set: {accel}")); }
        Err(_) => { let hk = st().cfg.hotkey.clone(); if register_cycle(&hk).is_ok() { st().hotkey_error.clear(); } }
    }
    push();
    match r { Ok(()) => json!({ "ok": true }), Err(e) => json!({ "ok": false, "error": e }) }
}

#[tauri::command(async)]
pub fn hotkey_set(accel: String) -> Value { set_hotkey(&accel) }

#[tauri::command(async)]
pub fn hotkey_reset() -> Value { set_hotkey(crate::config::DEFAULT_HOTKEY) }

// ---- plain settings
#[tauri::command(async)] pub fn overlay_set(v: bool) { set_flag(|c| c.overlay = v); }
#[tauri::command(async)] pub fn sound_set(v: bool) { set_flag(|c| c.sound = v); }
#[tauri::command(async)] pub fn speak_set(v: bool) { set_flag(|c| c.speak = v); }
#[tauri::command(async)] pub fn animspeed_set(v: u8) { set_flag(|c| c.anim_speed = v.min(2)); }
/// Lines from the page for the diagnostics log. The one-time "diag" report is kept to once per program run (the page is rebuilt whenever the window is).
#[tauri::command(async)]
pub fn page_log(m: String) {
    static DIAG_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if m.starts_with("diag") && DIAG_DONE.swap(true, std::sync::atomic::Ordering::SeqCst) { return; }
    log(&format!("page: {}", m.chars().take(300).collect::<String>()));
}
#[tauri::command(async)] pub fn hideonlaunch_set(v: bool) { set_flag(|c| c.hide_on_launch = v); }
#[tauri::command(async)] pub fn onlyrunning_set(v: bool) { set_flag(|c| c.only_running = v); }


#[tauri::command(async)]
pub fn open_kofi() { tray::open_path(KOFI_URL); }

#[tauri::command(async)]
pub fn open_github() { tray::open_path(&update::repo_url()); }

#[tauri::command(async)]
pub fn update_install() { update::install(); }

/// Right-click on the version: ask GitHub right now. Answers {status: "new" | "current" | "error", version}.
#[tauri::command(async)]
pub fn update_check_now() -> serde_json::Value { update::check_now() }

// ---- page lifecycle
#[tauri::command(async)]
pub fn page_ready() { wm::page_ready(); }

