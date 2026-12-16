//! Media-key capture: a low-level keyboard hook on its OWN thread with its own message loop, so a busy UI can never make
//! Windows time the hook out and let a media key leak through to other apps.
use crate::native::Key;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed},
        mpsc::{channel, Receiver, Sender},
        Mutex, OnceLock,
    },
    time::Instant,
};
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL}},
    UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, KillTimer, PeekMessageW, PostThreadMessageW, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx,
        HHOOK, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_SYSKEYDOWN, WM_TIMER,
    },
};

pub const LABEL: &str = "keyboard hook (own thread)";

enum Cmd { Arm(Sender<bool>), Disarm(Sender<()>) }

static ARMED: AtomicBool = AtomicBool::new(false);
static HELD: AtomicU8 = AtomicU8::new(0);
/// When each key last sent a key-down (auto-repeat included), in ms since start. A key whose release was never seen (a hook that was
/// swapped or timed out at the wrong moment) would otherwise stay "held" and every later press would be swallowed without effect.
static LAST_DOWN: [AtomicU64; 4] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];
static T0: OnceLock<Instant> = OnceLock::new();
/// Longer than the slowest keyboard auto-repeat delay; a gap this long between two key-downs means a new press.
const NEW_PRESS_GAP_MS: u64 = 1300;
fn now_ms() -> u64 { T0.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1 }
static EVENTS: OnceLock<Sender<(Key, bool)>> = OnceLock::new();
static THREAD: OnceLock<Option<(u32, Mutex<Sender<Cmd>>)>> = OnceLock::new();

/// Key events (key, injected-by-software) are delivered here; the receiver is drained by the caller.
pub fn init(tx: Sender<(Key, bool)>) { let _ = EVENTS.set(tx); }

fn bit(k: Key) -> u8 { 1 << (Key::ALL.iter().position(|x| *x == k).unwrap_or(0)) }

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == 0 && ARMED.load(Relaxed) {
        let kb = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if let Some(k) = Key::from_vk(kb.vkCode) {
            let b = bit(k);
            let m = wp.0 as u32;
            if m == WM_KEYDOWN || m == WM_SYSKEYDOWN {
                // fire once per physical press (auto-repeat does not count; a long silence since the last key-down does)
                let i = Key::ALL.iter().position(|x| *x == k).unwrap_or(0);
                let now = now_ms();
                let was_held = HELD.fetch_or(b, Relaxed) & b != 0;
                let last = LAST_DOWN[i].swap(now, Relaxed);
                if !was_held || now.saturating_sub(last) > NEW_PRESS_GAP_MS {
                    if let Some(tx) = EVENTS.get() { let _ = tx.send((k, kb.flags.0 & 0x10 != 0)); }
                }
            } else {
                HELD.fetch_and(!b, Relaxed);
            }
            return LRESULT(1);                           // swallow: nobody else gets this key
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

fn install(old: &mut Option<HHOOK>) -> bool {
    unsafe {
        let hm = GetModuleHandleW(None).ok().map(|m| m.into());
        let Ok(h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), hm, 0) else { return false };
        // new hook first, then drop the old one: no gap, and we move to the front of the chain
        if let Some(o) = old.replace(h) { let _ = UnhookWindowsHookEx(o); }
        true
    }
}

fn run(rx: Receiver<Cmd>, ready: Sender<u32>) {
    unsafe {
        let mut msg = MSG::default();
        // Windows gives a keyboard hook a few hundred milliseconds to answer; past that the key is let through to other apps.
        // This thread does nothing else, so it may always run first, however busy the rest of the PC (or this program's window) is.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);       // make sure this thread has a message queue
        let _ = ready.send(GetCurrentThreadId());
        let mut hook: Option<HHOOK> = None;
        let mut timer = 0usize;
        loop {
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() { break; }
            if msg.message == WM_APP {
                while let Ok(c) = rx.try_recv() {
                    match c {
                        Cmd::Arm(ack) => {
                            HELD.store(0, Relaxed);
                            ARMED.store(true, Relaxed);
                            let ok = hook.is_some() || install(&mut hook);
                            if ok && timer == 0 { timer = SetTimer(None, 0, 500, None); }   // keep re-hooking to stay first in line
                            let _ = ack.send(ok);
                        }
                        Cmd::Disarm(ack) => {
                            ARMED.store(false, Relaxed);
                            if timer != 0 { let _ = KillTimer(None, timer); timer = 0; }
                            if let Some(h) = hook.take() { let _ = UnhookWindowsHookEx(h); }
                            HELD.store(0, Relaxed);
                            let _ = ack.send(());
                        }
                    }
                }
            } else if msg.message == WM_TIMER && msg.wParam.0 == timer && timer != 0 {
                if ARMED.load(Relaxed) { install(&mut hook); }
            } else {
                DispatchMessageW(&msg);
            }
        }
    }
}

fn thread() -> Option<&'static (u32, Mutex<Sender<Cmd>>)> {
    THREAD.get_or_init(|| {
        let (tx, rx) = channel();
        let (rtx, rrx) = channel();
        std::thread::Builder::new().name("key-hook".into()).spawn(move || run(rx, rtx)).ok()?;
        let tid = rrx.recv_timeout(std::time::Duration::from_secs(5)).ok()?;
        Some((tid, Mutex::new(tx)))
    }).as_ref()
}

fn send(cmd: Cmd) -> bool {
    let Some((tid, tx)) = thread() else { return false };
    if crate::util::lock(tx).send(cmd).is_err() { return false; }
    unsafe { PostThreadMessageW(*tid, WM_APP, WPARAM(0), LPARAM(0)).is_ok() }
}

/// Arm the hook. False if Windows refused it (the caller then falls back to plain hotkeys).
pub fn start() -> bool {
    let (tx, rx) = channel();
    send(Cmd::Arm(tx)) && rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or(false)
}

pub fn stop() {
    let (tx, rx) = channel();
    if send(Cmd::Disarm(tx)) { let _ = rx.recv_timeout(std::time::Duration::from_secs(2)); }
}
