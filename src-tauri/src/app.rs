//! Application core: shared state, the key funnel (routing a media key to the one chosen app), app cycling, and the JSON the page sees.
use crate::{
    config::{self, Config, Target, DEFAULT_HOTKEY},
    hook, hotkeys, native::{self, Key}, smtc, tray, util::*, wm,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Mutex, MutexGuard, OnceLock,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

pub const KOFI_URL: &str = "https://ko-fi.com/cosmingurau";
pub const CYCLE_ID: i32 = 1;
const FALLBACK_ID: i32 = 0x10;

pub struct State {
    pub cfg: Config,
    pub running: HashSet<String>,
    pub icon_rev: HashMap<String, u32>,       // app id -> revision of its icon file (presence = the file exists)
    pub icon_counter: u32,
    pub win: Option<String>,                  // label of the live main window
    pub win_seq: u32,
    pub on_ready: Option<wm::ReadyAction>,
    pub taskbar_mode: bool,                   // true after the Minimize button: lives in the taskbar, no auto-hide, until the X is used
    pub modal_open: bool,
    pub last_hide: Option<Instant>,
    pub register_failed: Vec<String>,
    pub capture_mode: String,
    pub hotkey_error: String,
    pub recording_hotkey: bool,
    pub cycle_registered: bool,
    pub last_cycle: Option<Instant>,
    pub last_fire: HashMap<Key, Instant>,
    pub last_notice: Option<Instant>,
    pub elev: (String, bool, Option<Instant>),
    pub last_pushed: String,
    pub thumb_disabled: Option<bool>,
    pub scale: f64,                           // < 1 on small screens: the page is zoomed down so the window still fits the work area
    pub autostart_on: bool,
    pub display_gen: u64,
    pub creating: bool,                       // the main window is being created this very moment
    pub page_ok: bool,                        // the current window's page has loaded
    pub unused: Option<String>,               // label of a window prepared in advance and not opened yet
}

pub struct Shared { pub app: AppHandle, pub st: Mutex<State>, pub portable: bool }
static SHARED: OnceLock<Shared> = OnceLock::new();
static APPLY_LOCK: Mutex<()> = Mutex::new(());
static APPLY_QUEUED: AtomicBool = AtomicBool::new(false);

pub fn sh() -> &'static Shared { SHARED.get().expect("app not initialised") }
pub fn app() -> &'static AppHandle { &sh().app }
pub fn st() -> MutexGuard<'static, State> { lock(&sh().st) }

pub fn init(app: AppHandle, cfg: Config, icon_rev: HashMap<String, u32>) {
    // An installed copy has the uninstaller next to it; a portable one is just the exe.
    let portable = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| !d.join("uninstall.exe").exists())).unwrap_or(true);
    let state = State {
        cfg, running: HashSet::new(), icon_counter: icon_rev.len() as u32 + 1, icon_rev, win: None, win_seq: 0, on_ready: None,
        taskbar_mode: false, modal_open: false, last_hide: None, register_failed: vec![], capture_mode: "off".into(), hotkey_error: String::new(),
        recording_hotkey: false, cycle_registered: false, last_cycle: None, last_fire: HashMap::new(), last_notice: None,
        elev: (String::new(), false, None), last_pushed: String::new(), thumb_disabled: None, scale: 1.0, autostart_on: false, display_gen: 0,
        creating: false, page_ok: false, unused: None,
    };
    let _ = SHARED.set(Shared { app, st: Mutex::new(state), portable });
}

pub fn save() { let cfg = st().cfg.clone(); config::save(&cfg); }

// ---------------------------------------------------------------- state for the page
pub fn icon_url(s: &State, id: &str) -> String {
    match s.icon_rev.get(id) {
        Some(rev) => format!("http://mkficon.localhost/{}.png?v={rev}", config::icon_file(id).file_stem().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()),
        None => String::new(),
    }
}

fn target_elevated() -> bool {
    let (exe, cached) = {
        let s = st();
        let Some(t) = s.cfg.active() else { return false };
        (t.exe.clone(), if s.elev.0 == t.exe && s.elev.2.map(|i| i.elapsed() < Duration::from_secs(4)).unwrap_or(false) { Some(s.elev.1) } else { None })
    };
    if let Some(v) = cached { return v; }
    let v = native::elevated_target(&exe);
    st().elev = (exe, v, Some(Instant::now()));
    v
}

pub fn state_json() -> Value {
    let elevated = target_elevated();
    let s = st();
    let targets: Vec<Value> = s.cfg.targets.iter()
        .map(|t| json!({ "id": t.id, "name": t.name, "exe": t.exe, "path": t.path, "icon": icon_url(&s, &t.id), "running": s.running.contains(&t.exe) }))
        .collect();
    json!({
        "targets": targets, "activeId": s.cfg.active_id, "enabled": s.cfg.enabled, "autostart": s.autostart_on,
        "blocked": s.register_failed, "version": app().package_info().version.to_string(),
        "hotkey": s.cfg.hotkey, "hotkeyDefault": DEFAULT_HOTKEY, "hotkeyError": s.hotkey_error,
        "overlay": s.cfg.overlay, "sound": s.cfg.sound, "speak": s.cfg.speak, "onlyRunning": s.cfg.only_running,
        "hideOnLaunch": s.cfg.hide_on_launch, "animSpeed": s.cfg.anim_speed, "elevated": elevated, "update": crate::update::json(),
    })
}

pub fn push() {
    if let Some(_label) = wm::main_label() {
        let v = state_json();
        {
            let mut s = st();
            s.last_pushed = v.to_string();
        }
        let _ = app().emit("state", v);
        if st().taskbar_mode { wm::apply_thumb_buttons(false); }
    }
    tray::refresh();
}

/// The periodic refresh only bothers the page when something actually changed.
pub fn push_if_changed() {
    let Some(_label) = wm::main_label() else { return };
    let v = state_json();
    {
        let mut s = st();
        let j = v.to_string();
        if j == s.last_pushed { return; }
        s.last_pushed = j;
    }
    let _ = app().emit("state", v);
    if st().taskbar_mode { wm::apply_thumb_buttons(false); }
    tray::refresh();
}

pub fn refresh_running() {
    let r = native::running_set();
    st().running = r;
}

// ---------------------------------------------------------------- icons
pub fn fetch_icon(id: &str, path: &str) -> bool {
    let Some(png) = native::file_icon_png(path) else { return false };
    let f = config::icon_file(id);
    let _ = std::fs::create_dir_all(icons_dir());
    if std::fs::write(&f, png).is_err() { return false; }
    let mut s = st();
    s.icon_counter += 1;
    let rev = s.icon_counter;
    s.icon_rev.insert(id.to_string(), rev);
    true
}

/// Self-heal: any app whose icon file is missing gets it fetched again.
pub fn ensure_icons() -> usize {
    let missing: Vec<(String, String)> = {
        let s = st();
        s.cfg.targets.iter().filter(|t| !s.icon_rev.contains_key(&t.id) && !t.path.is_empty()).map(|t| (t.id.clone(), t.path.clone())).collect()
    };
    missing.iter().filter(|(id, p)| fetch_icon(id, p)).count()
}

// ---------------------------------------------------------------- key funnel
const NICE: [(&str, &str); 19] = [
    ("chrome", "Google Chrome"), ("msedge", "Microsoft Edge"), ("firefox", "Firefox"), ("brave", "Brave"), ("opera", "Opera"), ("vivaldi", "Vivaldi"),
    ("spotify", "Spotify"), ("vlc", "VLC"), ("wmplayer", "Windows Media Player"), ("itunes", "iTunes"), ("musicbee", "MusicBee"),
    ("foobar2000", "foobar2000"), ("aimp", "AIMP"), ("winamp", "Winamp"), ("mpc-hc64", "MPC-HC"), ("mpv", "mpv"), ("potplayermini64", "PotPlayer"),
    ("tidal", "TIDAL"), ("youtubemusic", "YouTube Music"),
];
pub fn prettify(exe_file: &str) -> String {
    let b = exe_file.strip_suffix(".exe").or_else(|| exe_file.strip_suffix(".EXE")).unwrap_or(exe_file);
    if let Some((_, n)) = NICE.iter().find(|(k, _)| *k == b.to_lowercase()) { return n.to_string(); }
    if b == b.to_lowercase() {
        let mut c = b.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    } else { b.to_string() }
}

/// Players with a documented command line that talks to the running instance.
fn cli_args(exe: &str, key: Key) -> Option<&'static str> {
    Some(match (exe, key) {
        ("musicbee.exe", Key::Play) => "/PlayPause", ("musicbee.exe", Key::Next) => "/Next", ("musicbee.exe", Key::Prev) => "/Previous", ("musicbee.exe", Key::Stop) => "/Stop",
        ("foobar2000.exe", Key::Play) => "/playpause", ("foobar2000.exe", Key::Next) => "/next", ("foobar2000.exe", Key::Prev) => "/prev", ("foobar2000.exe", Key::Stop) => "/stop",
        _ => return None,
    })
}
fn has_cli(exe: &str) -> bool { cli_args(exe, Key::Play).is_some() }

/// Apps that only listen to Windows' media session. A window message to them is unreliable and can leak to other apps.
fn session_only(exe: &str) -> bool { ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "spotify.exe"].contains(&exe) }

fn tokens_for(t: &Target) -> Vec<String> {
    let b = t.exe.strip_suffix(".exe").unwrap_or(&t.exe).to_string();
    let alias: &[&str] = match b.as_str() {
        "chrome" => &["chrome"], "msedge" => &["msedge", "edge"], "firefox" => &["firefox", "308046b0af4a39cb"], "brave" => &["brave"],
        "opera" => &["opera"], "vivaldi" => &["vivaldi"], "spotify" => &["spotify"], _ => &[],
    };
    let name: String = t.name.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect();
    let mut out: Vec<String> = vec![];
    for x in std::iter::once(b).chain(std::iter::once(name)).chain(alias.iter().map(|s| s.to_string())) {
        if x.len() >= 3 && !out.contains(&x) { out.push(x); }
    }
    out
}

/// Chromium/Electron apps (Feishin, Cider, TIDAL...) ignore media WM_APPCOMMAND messages: Windows then forwards them to whatever media
/// app was used last. So those apps get the media session, or their global hotkey, never a window message.
fn is_chromium(t: &Target) -> bool {
    static CACHE: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);
    if t.path.is_empty() { return false; }
    let mut g = lock(&CACHE);
    let m = g.get_or_insert_with(HashMap::new);
    *m.entry(t.path.clone()).or_insert_with(|| {
        Path::new(&t.path).parent().map(|d| d.join("chrome_100_percent.pak").exists() || d.join("resources.pak").exists()).unwrap_or(false)
    })
}

fn fail_text(reason: &str, n: &str) -> (String, &'static str, String) {
    match reason {
        "nosession" => (format!("{n} has nothing playing yet"), "Start playback in it once, then the keys will control it.", format!("{n} has no media session yet. Start playing in it once.")),
        "deaf" => (format!("{n} isn’t listening for media keys"), "Enable its media session or global media hotkeys setting (restart it if needed), then try again.", format!("{n} isn’t listening for media keys. Turn on its media session or global media hotkeys.")),
        "smtcdown" => ("Media control helper unavailable".into(), "Windows’ media-session service could not be reached. See the diagnostics log for details.", format!("Can’t control {n}: the media-session service could not be reached.")),
        _ => (format!("{n} isn’t running"), "Media keys go only to the chosen app, so nothing happened.", format!("{n} isn’t running, so nothing happened")),
    }
}

pub fn notify(title: &str, body: &str) {
    {
        let mut s = st();
        if s.last_notice.map(|t| t.elapsed() < Duration::from_secs(4)).unwrap_or(false) { return; }
        s.last_notice = Some(Instant::now());
    }
    tray::balloon(title, body);
}

pub fn on_key(key: Key, injected: bool) {
    let (t, capture_mode) = {
        let mut s = st();
        let Some(t) = s.cfg.active().cloned() else { return };
        let now = Instant::now();
        if s.last_fire.get(&key).map(|l| now.duration_since(*l) < Duration::from_millis(150)).unwrap_or(false) { return; }
        s.last_fire.insert(key, now);
        (t, s.capture_mode.clone())
    };
    let mut via = "";
    let mut reason = "";
    let mut hwnd: Option<Option<isize>> = None;
    let mut detail = if injected { "injected-by-software ".to_string() } else { String::new() };
    let win = |hwnd: &mut Option<Option<isize>>| -> Option<isize> { *hwnd.get_or_insert_with(|| native::find_window(&t.exe)) };   // looked up only when a route needs it
    if let (Some(arg), false) = (cli_args(&t.exe, key), t.path.is_empty()) {
        if win(&mut hwnd).is_some() {
            use std::os::windows::process::CommandExt;
            match std::process::Command::new(&t.path).arg(arg).creation_flags(0x0800_0000 | 0x0000_0008).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
                Ok(_) => {}
                Err(_) => {}
            }
            via = "command line";
        } else { reason = "notrunning"; }
    } else {
        let r = smtc::send(key, tokens_for(&t));
        detail += &format!("sessions=[{}]{}{}{}", r.sessions.join(", "), r.error.as_ref().map(|e| format!(" err={e}")).unwrap_or_default(),
            if r.unavailable { " smtc-unavailable" } else { "" }, if r.timeout { " smtc-slow" } else { "" });
        if r.via.is_some() { via = "media session"; }                // matched: never also send anything else
        else if r.timeout { via = "media session"; }                  // command may still land; a second one would double it
        else if is_chromium(&t) && !session_only(&t.exe) {
            // No media session. Apps like this often listen for the media keys as a global hotkey instead. Hand the key to that
            // app's own hotkey listener directly: no keystroke is replayed, so no other app can react to it.
            let hw = win(&mut hwnd);
            let held = hw.is_some() && capture_mode.starts_with("keyboard hook") && native::hotkey_held(key);
            let posted = if held { native::post_hotkey(&t.exe, key) } else { 0 };
            detail += &format!(" chromium=yes hotkeyHeld={held} posted={posted}");
            if posted > 0 { via = "global hotkey"; } else { reason = if hw.is_some() { "deaf" } else { "notrunning" }; }
        }
        else if !session_only(&t.exe) && win(&mut hwnd).map(|h| native::send_app_command(h, key)).unwrap_or(false) { via = "window message"; }
        else if r.unavailable { reason = if win(&mut hwnd).is_some() { "smtcdown" } else { "notrunning" }; }
        else { reason = if win(&mut hwnd).is_some() || !r.sessions.is_empty() { "nosession" } else { "notrunning" }; }
    }
    let ok = !via.is_empty();
    log(&format!("{} [{}] -> {} ({}) window={} via={} funnel-window={} {}", key.label(), capture_mode, t.name, t.exe,
        match hwnd { None => "skipped", Some(None) => "none", Some(Some(_)) => "found" },
        if ok { via.to_string() } else { format!("NONE:{reason}") }, wm::window_state(), detail));
    let (title, body, msg) = fail_text(reason, &t.name);
    if !ok { notify(&title, body); }
    if let Some(_label) = wm::main_label() {
        let _ = app().emit("key", json!({ "key": key.id(), "label": key.label(), "ok": ok, "via": via, "msg": msg, "target": t.name }));
    }
}

/// A click on an on-screen media key (window or taskbar preview): same route as the physical key, even while the funnel is paused.
pub fn press_key(id: &str) {
    let Some(key) = Key::from_id(id) else { return };
    if st().cfg.active().is_none() { return; }
    let paused = !st().cfg.enabled;
    std::thread::spawn(move || { on_key(key, false); if paused { sync_helper(); } });   // a paused funnel keeps no helper around afterwards
}

pub fn sync_helper() {
    let s = st();
    let need = s.cfg.enabled && s.cfg.active().map(|t| !has_cli(&t.exe)).unwrap_or(false);
    drop(s);
    if need { smtc::start(); } else { smtc::stop(); }
}

fn do_apply_shortcuts() {
    for k in Key::ALL { hotkeys::unregister(FALLBACK_ID + Key::ALL.iter().position(|x| *x == k).unwrap_or(0) as i32); }
    st().register_failed.clear();
    sync_helper();
    let live = { let s = st(); s.cfg.enabled && s.cfg.active().is_some() };
    if !live { hook::stop(); st().capture_mode = "off".into(); return; }
    if hook::start() {
        st().capture_mode = hook::LABEL.into();
        log(&format!("capture: {}", hook::LABEL));
        return;
    }
    st().capture_mode = "hotkey fallback".into();
    log("capture: hotkey fallback (hook unavailable)");
    for (i, k) in Key::ALL.iter().enumerate() {
        if hotkeys::register(FALLBACK_ID + i as i32, 0, k.vk()).is_err() { st().register_failed.push(k.label().to_string()); }
    }
}

/// One run at a time; a burst of requests collapses into a single follow-up run (it reads the latest config anyway).
pub fn apply_shortcuts_blocking() {
    if APPLY_QUEUED.swap(true, SeqCst) { return; }
    let _g = lock(&APPLY_LOCK);
    APPLY_QUEUED.store(false, SeqCst);
    do_apply_shortcuts();
}
pub fn refresh() { std::thread::spawn(|| { apply_shortcuts_blocking(); push(); }); }

pub fn activate(id: &str) {
    { let mut s = st(); s.cfg.active_id = Some(id.to_string()); s.cfg.enabled = true; }
    save();
    refresh();
}

// ---------------------------------------------------------------- cycle hotkey + overlay
pub const HOTKEY_IN_USE: &str = "Another app already uses that shortcut.";
static CYCLE_LOCK: Mutex<()> = Mutex::new(());

pub fn register_cycle(accel: &str) -> Result<(), String> {
    let _g = lock(&CYCLE_LOCK);            // one registration at a time (the page, the start-up retry and the tray can all ask)
    if st().cycle_registered { hotkeys::unregister(CYCLE_ID); st().cycle_registered = false; }
    if accel.is_empty() { return Ok(()); }
    let invalid = || "That shortcut isn’t valid.".to_string();
    let (mods, vk) = hotkeys::parse_accel(accel).ok_or_else(invalid)?;
    match hotkeys::register(CYCLE_ID, mods, vk) {
        Ok(()) => { st().cycle_registered = true; Ok(()) }
        Err(hotkeys::RegErr::InUse) => Err(HOTKEY_IN_USE.into()),
        Err(_) => Err(invalid()),
    }
}

/// A shortcut that another program holds at start-up (typically an older copy that is still shutting down) is tried again
/// quietly until it is free, so nobody has to re-enter it by hand.
pub fn retry_cycle_until_free() {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, SeqCst) { return; }
    std::thread::spawn(|| {
        let mut waited = 0u64;
        loop {
            let step = if waited < 60_000 { 2_000 } else { 20_000 };
            std::thread::sleep(Duration::from_millis(step));
            waited += step;
            let (pending, recording, hk) = { let s = st(); (s.hotkey_error == HOTKEY_IN_USE, s.recording_hotkey, s.cfg.hotkey.clone()) };
            if !pending { break; }
            if recording { continue; }
            if register_cycle(&hk).is_ok() {
                st().hotkey_error.clear();
                log(&format!("shortcut {hk} is free now: registered"));
                push();
                break;
            }
        }
        RUNNING.store(false, SeqCst);
    });
}

pub fn on_hotkey(id: i32) {
    if id == CYCLE_ID { cycle_target(); return; }
    if let Some(k) = Key::ALL.get((id - FALLBACK_ID) as usize) { on_key(*k, false); }
}

pub fn cycle_target() {
    {
        let mut s = st();
        let now = Instant::now();
        if s.last_cycle.map(|l| now.duration_since(l) < Duration::from_millis(250)).unwrap_or(false) { return; }   // swallow auto-repeat
        s.last_cycle = Some(now);
        if s.cfg.targets.is_empty() { return; }
    }
    let only = st().cfg.only_running;
    if only { refresh_running(); }
    let (next, idx, n, changed, was_off, hotkey) = {
        let s = st();
        let pool: Vec<&Target> = s.cfg.targets.iter().filter(|t| !only || s.running.contains(&t.exe) || Some(&t.id) == s.cfg.active_id.as_ref()).collect();
        let n = pool.len();
        if n == 0 { return; }
        let i = pool.iter().position(|t| Some(&t.id) == s.cfg.active_id.as_ref());
        let ni = i.map(|i| (i + 1) % n).unwrap_or(0);
        let next = pool[ni].clone();
        (next.clone(), ni, n, Some(&next.id) != s.cfg.active_id.as_ref(), !s.cfg.enabled, s.cfg.hotkey.clone())
    };
    if changed || was_off { activate(&next.id); }
    log(&format!("hotkey {hotkey}: -> {}{}", next.name, if only { " (running apps only)" } else { "" }));
    if changed || was_off { wm::show_overlay(&next, idx, n, false); }
}

/// Window of the tray/overlay/hotkey side effects when the funnel itself changes.
pub fn set_flag(f: impl FnOnce(&mut Config)) { { let mut s = st(); f(&mut s.cfg); } save(); push(); }
