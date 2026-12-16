//! Controls a specific app's Windows media session (SMTC), the channel browsers, Spotify and most modern players use.
//! Talks to Windows directly through WinRT: no helper process is needed.
use crate::native::Key;
use std::{
    sync::{
        atomic::{AtomicU8, Ordering::Relaxed},
        mpsc::channel,
        Arc, Mutex,
    },
    time::Duration,
};
use windows::{
    Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager,
    Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};

#[derive(Default, Debug)]
pub struct SmtcResult {
    /// The session of the chosen app was found and sent the command.
    pub via: Option<String>,
    pub sessions: Vec<String>,
    pub error: Option<String>,
    /// Windows' media-session service could not be reached at all.
    pub unavailable: bool,
    /// No answer in time (the command may still land).
    pub timeout: bool,
}

struct Mgr(Manager);
// The session manager is an agile WinRT object: it can be used from any thread.
unsafe impl Send for Mgr {}
static MGR: Mutex<Option<Mgr>> = Mutex::new(None);

fn manager() -> windows::core::Result<Manager> {
    if let Some(m) = crate::util::lock(&MGR).as_ref() { return Ok(m.0.clone()); }
    let m = Manager::RequestAsync()?.join()?;
    *crate::util::lock(&MGR) = Some(Mgr(m.clone()));
    Ok(m)
}

/// Warm the manager up (called when the chosen app is controlled through the media session).
pub fn start() {
    if crate::util::lock(&MGR).is_some() { return; }
    std::thread::spawn(|| unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let _ = manager(); });
}

/// Release it again when no app needs it.
pub fn stop() { *crate::util::lock(&MGR) = None; }

fn work(key: Key, tokens: &[String], stage: &AtomicU8) -> SmtcResult {
    let mut r = SmtcResult::default();
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let mgr = match manager() {
        Ok(m) => m,
        Err(e) => { r.unavailable = true; r.error = Some(e.message()); return r; }
    };
    stage.store(1, Relaxed);
    let sessions = match mgr.GetSessions() {
        Ok(s) => s,
        Err(e) => { r.error = Some(e.message()); return r; }
    };
    for s in sessions {
        let Ok(id) = s.SourceAppUserModelId() else { continue };
        let id = id.to_string();
        r.sessions.push(id.clone());
        if r.via.is_some() { continue; }
        let lower = id.to_lowercase();
        if !tokens.iter().any(|t| !t.is_empty() && lower.contains(t)) { continue; }
        let op = match key {
            Key::Play => s.TryTogglePlayPauseAsync(),
            Key::Next => s.TrySkipNextAsync(),
            Key::Prev => s.TrySkipPreviousAsync(),
            Key::Stop => s.TryStopAsync(),
        };
        match op.and_then(|o| o.join()) {
            Ok(_) => {}
            Err(e) => r.error = Some(e.message()),
        }
        r.via = Some(id);        // matched: never also send anything else
    }
    r
}

/// Send `key` to the session whose app id contains one of `tokens`.
pub fn send(key: Key, tokens: Vec<String>) -> SmtcResult {
    let (tx, rx) = channel();
    let stage = Arc::new(AtomicU8::new(0));
    let st = stage.clone();
    std::thread::spawn(move || { let _ = tx.send(work(key, &tokens, &st)); });
    match rx.recv_timeout(Duration::from_millis(3500)) {
        Ok(r) => r,
        Err(_) => SmtcResult { timeout: stage.load(Relaxed) == 1, unavailable: stage.load(Relaxed) == 0, ..Default::default() },
    }
}
