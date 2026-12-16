//! Small helpers: data folders, the diagnostics log, timers.
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Settings, icons and the log keep living in `%APPDATA%\Media Key Funnel`, exactly where the Electron build kept them,
/// so an existing installation's settings carry over unchanged.
pub fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Media Key Funnel")
}
/// The web view's own profile (cache etc.) is disposable, so it lives in the non-roaming folder.
pub fn webview_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Media Key Funnel").join("webview")
}
pub fn cfg_path() -> PathBuf { data_dir().join("config.json") }
pub fn log_path() -> PathBuf { data_dir().join("funnel.log") }
pub fn icons_dir() -> PathBuf { data_dir().join("icons") }

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

/// NUL-terminated UTF-16 for Win32.
pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

/// Run `f` on a new thread after `ms` milliseconds.
pub fn after(ms: u64, f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        f();
    });
}

pub fn now_ms() -> u128 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0) }

/// `2026-12-13T10:20:30.123Z`
fn iso_now() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let (secs, ms) = (d.as_secs() as i64, d.subsec_millis());
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

static LOG_LOCK: Mutex<()> = Mutex::new(());

/// Diagnostics log. Rotates (keeps the previous one) instead of wiping.
pub fn log(msg: &str) {
    let _g = lock(&LOG_LOCK);
    let p = log_path();
    let _ = fs::create_dir_all(p.parent().unwrap_or(&p));
    if fs::metadata(&p).map(|m| m.len() > 200_000).unwrap_or(false) {
        let old = p.with_file_name("funnel.old.log");
        let _ = fs::remove_file(&old);
        let _ = fs::rename(&p, &old);
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{}  {}", iso_now(), msg);
    }
}
