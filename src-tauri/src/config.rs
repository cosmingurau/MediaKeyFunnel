//! Settings file. Same location and JSON layout as the Electron version (camelCase keys), written atomically with a backup copy.
use crate::util::*;
use serde_json::{json, Map, Value};
use std::fs;

pub const DEFAULT_HOTKEY: &str = "Control+Alt+PageUp";

#[derive(Clone, Debug)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub exe: String,
    pub path: String,
    extra: Map<String, Value>,
}

impl Target {
    pub fn new(id: String, name: String, exe: String, path: String) -> Self { Self { id, name, exe, path, extra: Map::new() } }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub targets: Vec<Target>,
    pub active_id: Option<String>,
    pub enabled: bool,
    pub hotkey: String,
    pub overlay: bool,
    pub sound: bool,
    pub speak: bool,
    pub only_running: bool,
    pub hide_on_launch: bool,
    pub autostart_path: String,
    /// Where the person last left the window (screen pixels, top-left corner); None = the default corner.
    pub window_pos: Option<(i32, i32)>,
    /// Set once this build has taken over a config written by the Electron version.
    pub engine: String,
    /// Pace of the funnel animation: 0 = 1x (144 Hz pace), 1 = 0.625x (90 Hz pace), 2 = 0.417x (60 Hz pace).
    pub anim_speed: u8,
    /// Newest release version known to exist (so the Update button is still there after a restart); empty when up to date.
    pub update_version: String,
    extra: Map<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            targets: vec![], active_id: None, enabled: true, hotkey: DEFAULT_HOTKEY.into(), overlay: true, sound: false, speak: false,
            only_running: true, hide_on_launch: false, autostart_path: String::new(), window_pos: None, engine: String::new(), anim_speed: 0, update_version: String::new(), extra: Map::new(),
        }
    }
}

const KNOWN: [&str; 14] = ["targets", "activeId", "enabled", "hotkey", "overlay", "sound", "speak", "onlyRunning", "hideOnLaunch", "autostartPath", "windowPos", "engine", "animSpeed", "updateVersion"];

// JavaScript-style truthiness, so a hand-edited or older config behaves the way it did before.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
fn s(v: &Value) -> Option<String> { v.as_str().map(str::to_string) }

impl Config {
    /// Accepts anything and returns a valid config (never fails).
    pub fn sanitize(raw: &Value) -> Config {
        let mut c = Config::default();
        let Some(o) = raw.as_object() else { return c };
        if let Some(v) = o.get("enabled") { c.enabled = truthy(v); }
        if let Some(v) = o.get("overlay") { c.overlay = !matches!(v, Value::Bool(false)); }
        if let Some(v) = o.get("sound") { c.sound = truthy(v); }
        if let Some(v) = o.get("speak") { c.speak = truthy(v); }
        if let Some(v) = o.get("onlyRunning") { c.only_running = !matches!(v, Value::Bool(false)); }
        if let Some(v) = o.get("hideOnLaunch") { c.hide_on_launch = truthy(v); }
        if let Some(h) = o.get("hotkey").and_then(s) { if !h.is_empty() { c.hotkey = h; } }
        if let Some(p) = o.get("autostartPath").and_then(s) { c.autostart_path = p; }
        if let Some(a) = o.get("windowPos").and_then(|v| v.as_array()) {
            if let (Some(x), Some(y)) = (a.first().and_then(|v| v.as_i64()), a.get(1).and_then(|v| v.as_i64())) {
                if x.abs() < 100_000 && y.abs() < 100_000 { c.window_pos = Some((x as i32, y as i32)); }
            }
        }
        if let Some(p) = o.get("engine").and_then(s) { c.engine = p; }
        if let Some(p) = o.get("updateVersion").and_then(s) { c.update_version = p; }
        if let Some(n) = o.get("animSpeed").and_then(|v| v.as_u64()) { c.anim_speed = n.min(2) as u8; }
        c.active_id = o.get("activeId").and_then(s);
        let mut seen = std::collections::HashSet::new();
        if let Some(list) = o.get("targets").and_then(Value::as_array) {
            for t in list {
                let Some(t) = t.as_object() else { continue };
                let (Some(id), Some(exe)) = (t.get("id").and_then(s), t.get("exe").and_then(s)) else { continue };
                if exe.is_empty() || !seen.insert(id.clone()) { continue; }
                let name = t.get("name").and_then(s).filter(|n| !n.is_empty()).unwrap_or_else(|| exe.clone());
                let path = t.get("path").and_then(s).unwrap_or_default();
                let mut extra = t.clone();
                for k in ["id", "name", "exe", "path"] { extra.remove(k); }
                c.targets.push(Target { id, name, exe, path, extra });
            }
        }
        for (k, v) in o { if !KNOWN.contains(&k.as_str()) { c.extra.insert(k.clone(), v.clone()); } }
        c
    }

    pub fn to_json(&self) -> Value {
        let mut m = self.extra.clone();
        let targets: Vec<Value> = self.targets.iter().map(|t| {
            let mut o = t.extra.clone();
            o.insert("id".into(), json!(t.id)); o.insert("name".into(), json!(t.name));
            o.insert("exe".into(), json!(t.exe)); o.insert("path".into(), json!(t.path));
            Value::Object(o)
        }).collect();
        m.insert("targets".into(), Value::Array(targets));
        m.insert("activeId".into(), json!(self.active_id));
        m.insert("enabled".into(), json!(self.enabled));
        m.insert("hotkey".into(), json!(self.hotkey));
        m.insert("overlay".into(), json!(self.overlay));
        m.insert("sound".into(), json!(self.sound));
        m.insert("speak".into(), json!(self.speak));
        m.insert("onlyRunning".into(), json!(self.only_running));
        m.insert("hideOnLaunch".into(), json!(self.hide_on_launch));
        m.insert("autostartPath".into(), json!(self.autostart_path));
        if let Some((x, y)) = self.window_pos { m.insert("windowPos".into(), json!([x, y])); }
        m.insert("engine".into(), json!(self.engine));
        m.insert("animSpeed".into(), json!(self.anim_speed));
        m.insert("updateVersion".into(), json!(self.update_version));
        Value::Object(m)
    }

    pub fn active(&self) -> Option<&Target> { self.targets.iter().find(|t| Some(&t.id) == self.active_id.as_ref()) }
}

pub fn icon_file(id: &str) -> std::path::PathBuf {
    let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    icons_dir().join(format!("{safe}.png"))
}

pub struct Loaded { pub cfg: Config, pub needs_save: bool, pub first_run_of_this_engine: bool }

/// Reads config.json, falling back to the backup copy. Older versions kept icons inside the config as data URLs: those move out into files.
pub fn load() -> Loaded {
    let path = cfg_path();
    let bak = path.with_file_name("config.json.bak");
    let mut raw: Option<Value> = None;
    let mut from_backup = false;
    for (i, f) in [&path, &bak].into_iter().enumerate() {
        if let Ok(t) = fs::read_to_string(f) {
            if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')) {
                raw = Some(v); from_backup = i == 1; break;
            }
        }
    }
    let mut needs_save = false;
    if from_backup { log("config.json unreadable: restored from backup"); needs_save = true; }
    let existed = raw.is_some();
    let mut cfg = Config::sanitize(raw.as_ref().unwrap_or(&Value::Null));
    for t in &mut cfg.targets {
        if let Some(Value::String(data)) = t.extra.get("icon") {
            if let Some(b64) = data.strip_prefix("data:image/").and_then(|r| r.split_once(";base64,")).map(|(_, b)| b) {
                use base64::Engine;
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                    let _ = fs::create_dir_all(icons_dir());
                    let _ = fs::write(icon_file(&t.id), bytes);
                }
            }
            needs_save = true;
        }
        if t.extra.remove("icon").is_some() { needs_save = true; }
    }
    let first = cfg.engine != "tauri";
    if first { needs_save = needs_save || existed; }
    Loaded { cfg, needs_save, first_run_of_this_engine: first && existed }
}

/// Atomic save: temp file, keep the last good copy as .bak, then swap it in.
pub fn save(cfg: &Config) {
    let path = cfg_path();
    let _ = fs::create_dir_all(path.parent().unwrap_or(&path));
    let Ok(data) = serde_json::to_string_pretty(&cfg.to_json()) else { return };
    let tmp = path.with_file_name("config.json.tmp");
    if fs::write(&tmp, &data).is_err() { return; }
    if fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).is_some() {
        let _ = fs::copy(&path, path.with_file_name("config.json.bak"));
    }
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::write(&path, &data);
        let _ = fs::remove_file(&tmp);
    }
}
