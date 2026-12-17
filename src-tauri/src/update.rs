//! Updates: every hour (one small, usually empty request) the program asks GitHub whether a newer release exists. If so, the settings page
//! gets an "Update" button, which stays (it is saved) until the program has been updated.
//! Clicking it asks GitHub for the very latest release, downloads the matching file (Setup for an installed copy, Portable for a portable one) without any browser window,
//! then starts the installer, or swaps the portable exe and restarts.
use crate::{app::*, tray, util::*};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{atomic::{AtomicBool, Ordering::SeqCst}, Mutex},
    time::Duration,
};

/// The GitHub repository releases are taken from ("owner/name"). The only place that names it.
pub const REPO: &str = "cosmingurau/MediaKeyFunnel";
pub fn repo_url() -> String { format!("https://github.com/{REPO}") }

/// First check shortly after start-up (never slows the start), then every hour. A failed check (no network yet after sign-in) is retried sooner.
const FIRST_CHECK: Duration = Duration::from_secs(60);
const EVERY: Duration = Duration::from_secs(3600);
const RETRY: Duration = Duration::from_secs(15 * 60);
const MAX_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Clone, Debug)]
struct Found { version: String, name: String, url: String, size: u64, sha256: Option<String> }

enum Latest { Unchanged, UpToDate, Newer(Found), NoAsset(String) }

static KNOWN: Mutex<Option<String>> = Mutex::new(None);    // newest version known to exist: what the button announces (also saved in the settings file)
static ETAG: Mutex<Option<String>> = Mutex::new(None);     // lets GitHub answer "unchanged" (304) with an empty body, which is also free of rate limits
static CHECK_LOCK: Mutex<()> = Mutex::new(());             // one conversation with GitHub at a time
static BUSY: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);

/// What the page needs to know.
pub fn json() -> Value {
    let k = lock(&KNOWN);
    json!({ "available": k.is_some(), "version": k.clone(), "busy": BUSY.load(SeqCst), "failed": FAILED.load(SeqCst) })
}

fn agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .redirects(5)
        .user_agent(&format!("MediaKeyFunnel/{}", app().package_info().version))
        .build())
}

fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let mut p = core.split('.').map(|x| x.parse::<u64>().ok());
    Some((p.next()??, p.next().flatten().unwrap_or(0), p.next().flatten().unwrap_or(0)))
}
fn current() -> Option<(u64, u64, u64)> { parse_version(&app().package_info().version.to_string()) }

/// Asks GitHub for the latest (non-prerelease: that is what `/releases/latest` returns) release.
/// `use_etag`: let GitHub answer "unchanged" cheaply (the hourly check); the Update button and the manual check always ask for the full answer.
fn fetch_latest(use_etag: bool) -> Result<Latest, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut req = agent()?.get(&url).set("Accept", "application/vnd.github+json").set("X-GitHub-Api-Version", "2022-11-28");
    if use_etag { if let Some(t) = lock(&ETAG).clone() { req = req.set("If-None-Match", &t); } }
    let resp = match req.call() {
        Ok(r) => r,
        Err(ureq::Error::Status(304, _)) => return Ok(Latest::Unchanged),
        Err(ureq::Error::Status(404, _)) => return Ok(Latest::UpToDate),      // no release published (any more)
        Err(ureq::Error::Status(c, _)) => return Err(format!("HTTP {c}")),
        Err(e) => return Err(e.to_string()),
    };
    let etag = resp.header("ETag").map(str::to_string);
    let v: Value = serde_json::from_reader(resp.into_reader().take(4_000_000)).map_err(|e| e.to_string())?;
    *lock(&ETAG) = etag;

    let tag = v.get("tag_name").and_then(Value::as_str).unwrap_or_default();
    let (Some(latest), Some(mine)) = (parse_version(tag), current()) else { return Err(format!("unreadable version \"{tag}\"")) };
    if latest <= mine { return Ok(Latest::UpToDate); }

    let suffix = if sh().portable { "-portable.exe" } else { "-setup.exe" };
    let prefix = format!("{}/releases/download/", repo_url());
    let found = v.get("assets").and_then(Value::as_array).into_iter().flatten().find_map(|a| {
        let name = a.get("name")?.as_str()?;
        let url = a.get("browser_download_url")?.as_str()?;
        if !name.to_lowercase().ends_with(suffix) || !url.starts_with(&prefix) { return None; }
        Some(Found {
            version: format!("{}.{}.{}", latest.0, latest.1, latest.2), name: name.to_string(), url: url.to_string(),
            size: a.get("size").and_then(Value::as_u64).unwrap_or(0),
            sha256: a.get("digest").and_then(Value::as_str).and_then(|d| d.strip_prefix("sha256:")).map(str::to_lowercase),
        })
    });
    Ok(match found { Some(f) => Latest::Newer(f), None => Latest::NoAsset(tag.to_string()) })
}

/// Remembers (in memory and in the settings file) which newer version exists, and tells the page.
fn set_known(v: Option<String>) {
    *lock(&KNOWN) = v.clone();
    let nv = v.unwrap_or_default();
    let changed = { let mut s = st(); if s.cfg.update_version != nv { s.cfg.update_version = nv; true } else { false } };
    if changed { save(); }
    push();
}

fn apply(l: &Latest) {
    match l {
        Latest::Unchanged => {}
        Latest::UpToDate => set_known(None),
        Latest::Newer(f) => { log(&format!("update: version {} is available ({})", f.version, f.name)); set_known(Some(f.version.clone())); }
        Latest::NoAsset(t) => { log(&format!("update: version {t} exists but has no {} file", if sh().portable { "portable" } else { "setup" })); set_known(None); }
    }
}

/// The hourly check.
fn check() -> Result<(), String> {
    let _g = lock(&CHECK_LOCK);
    let l = fetch_latest(true)?;
    apply(&l);
    Ok(())
}

/// Right-click on the version in Settings: ask now. {status: "new" | "current" | "error", version}
pub fn check_now() -> Value {
    let _g = lock(&CHECK_LOCK);
    match fetch_latest(false) {
        Ok(l) => { apply(&l); let v = lock(&KNOWN).clone(); json!({ "status": if v.is_some() { "new" } else { "current" }, "version": v }) }
        Err(e) => { log(&format!("update: manual check failed ({e})")); json!({ "status": "error" }) }
    }
}

/// Background checking. Called once at start-up.
pub fn start() {
    cleanup();
    // an update found in an earlier run is still on offer (unless this program has caught up with it in the meantime)
    let saved = st().cfg.update_version.clone();
    if !saved.is_empty() {
        match (parse_version(&saved), current()) {
            (Some(v), Some(c)) if v > c => *lock(&KNOWN) = Some(saved),
            _ => set_known(None),
        }
    }
    std::thread::spawn(|| {
        std::thread::sleep(FIRST_CHECK);
        loop {
            let wait = match check() { Ok(()) => EVERY, Err(e) => { log(&format!("update: check failed ({e})")); RETRY } };
            std::thread::sleep(wait);
        }
    });
}

// ---------------------------------------------------------------- installing
fn exe() -> PathBuf { std::env::current_exe().unwrap_or_default() }
fn sibling(ext: &str) -> PathBuf { let e = exe(); let mut n = e.file_name().unwrap_or_default().to_os_string(); n.push(ext); e.with_file_name(n) }
fn temp_dir() -> PathBuf { std::env::temp_dir().join("Media Key Funnel update") }

/// Leftovers of an earlier update (the replaced exe of a portable copy, an interrupted download).
fn cleanup() {
    std::thread::spawn(|| {
        for delay in [0u64, 15] {
            std::thread::sleep(Duration::from_secs(delay));
            let _ = std::fs::remove_file(sibling(".old"));
            let _ = std::fs::remove_file(sibling(".new"));
            let _ = std::fs::remove_dir_all(temp_dir());
        }
    });
}

/// Streams `a` to `dest`, checking size, "MZ" header and (when GitHub gives one) the SHA-256.
fn download(a: &Found, dest: &Path) -> Result<(), String> {
    let r = (|| {
        let resp = agent()?.get(&a.url).call().map_err(|e| e.to_string())?;
        let mut rd = resp.into_reader();
        let mut f = std::fs::File::create(dest).map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
        let (mut h, mut total, mut buf, mut head) = (Sha256::new(), 0u64, vec![0u8; 64 * 1024], [0u8; 2]);
        loop {
            let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 { break; }
            if total == 0 && n >= 2 { head.copy_from_slice(&buf[..2]); }
            total += n as u64;
            if total > MAX_BYTES { return Err("file is far larger than expected".into()); }
            h.update(&buf[..n]);
            f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        }
        f.flush().map_err(|e| e.to_string())?;
        if &head != b"MZ" { return Err("not a Windows program".into()); }
        if a.size > 0 && total != a.size { return Err(format!("size {total} instead of {}", a.size)); }
        if let Some(want) = &a.sha256 {
            let got = format!("{:x}", h.finalize());
            if &got != want { return Err("checksum does not match".into()); }
        }
        Ok(())
    })();
    if r.is_err() { let _ = std::fs::remove_file(dest); }
    r
}

pub fn install() {
    if lock(&KNOWN).is_none() { return; }
    if BUSY.swap(true, SeqCst) { return; }
    FAILED.store(false, SeqCst);
    push();
    std::thread::spawn(|| match do_install() {
        Ok(true) => {}                                              // installer started / restarting: stays "busy" until this program ends
        Ok(false) => { BUSY.store(false, SeqCst); push(); }         // nothing newer after all (the button went away)
        Err(e) => { log(&format!("update: failed ({e})")); FAILED.store(true, SeqCst); BUSY.store(false, SeqCst); push(); }
    });
}

/// Always goes for the newest release, not for whichever version the button was announcing.
fn do_install() -> Result<bool, String> {
    let found = {
        let _g = lock(&CHECK_LOCK);
        match fetch_latest(false)? { Latest::Newer(f) => { set_known(Some(f.version.clone())); f } other => { apply(&other); return Ok(false); } }
    };
    if sh().portable { install_portable(&found)?; } else { install_setup(&found)?; }
    Ok(true)
}

/// Installed copy: the setup file is started (it shows its own "Update" page and keeps all settings), and this program steps aside
/// so that the installer does not have to ask for it to be closed.
fn install_setup(f: &Found) -> Result<(), String> {
    let dir = temp_dir();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(&f.name);
    log(&format!("update: downloading {}", f.url));
    download(f, &file)?;
    log("update: starting the installer");
    if Command::new(&file).spawn().is_err() { tray::open_path(&file.to_string_lossy()); }   // e.g. needs elevation: let the shell ask
    after(1500, || app().exit(0));
    Ok(())
}

/// Portable copy: the new exe is downloaded next to the running one, the running one is renamed out of the way (Windows allows
/// that, not overwriting), the new one takes its name, and a hidden helper starts it once this process has ended.
fn install_portable(f: &Found) -> Result<(), String> {
    let (cur, new, old) = (exe(), sibling(".new"), sibling(".old"));
    log(&format!("update: downloading {}", f.url));
    download(f, &new)?;
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(&cur, &old) {
        let _ = std::fs::remove_file(&new);
        tray::open_path(&format!("{}/releases/latest", repo_url()));       // e.g. a protected folder: let the person do it by hand
        return Err(format!("cannot replace the program in this folder ({e}); opened the release page instead"));
    }
    if let Err(e) = std::fs::rename(&new, &cur) {
        let _ = std::fs::rename(&old, &cur);
        let _ = std::fs::remove_file(&new);
        return Err(format!("cannot put the new version in place ({e})"));
    }
    log("update: replaced, restarting");
    // a second copy would only hand over to this one (single instance), so it is started after this one is gone
    let cmd = format!("/C ping -n 3 127.0.0.1 >nul & start \"\" \"{}\"", cur.display());
    Command::new("cmd.exe").raw_arg(cmd).creation_flags(0x0800_0000).spawn().map_err(|e| format!("cannot restart: {e}"))?;
    after(300, || app().exit(0));
    Ok(())
}
