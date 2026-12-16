//! Global hotkeys (RegisterHotKey) on a dedicated message-loop thread: the "switch app" shortcut, and the fallback
//! registration of the four media keys when the keyboard hook is unavailable.
use crate::util::lock;
use std::sync::{
    mpsc::{channel, Receiver, Sender},
    Mutex, OnceLock,
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN},
        WindowsAndMessaging::{DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY},
    },
};

#[derive(Debug, PartialEq)]
pub enum RegErr { Invalid, InUse }

enum Cmd { Reg(i32, u32, u32, Sender<Result<(), RegErr>>), Unreg(i32, Sender<()>) }

static HANDLER: OnceLock<fn(i32)> = OnceLock::new();
static THREAD: OnceLock<Option<(u32, Mutex<Sender<Cmd>>)>> = OnceLock::new();

pub fn set_handler(f: fn(i32)) { let _ = HANDLER.set(f); }

fn run(rx: Receiver<Cmd>, ready: Sender<u32>) {
    unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_APP {
                while let Ok(c) = rx.try_recv() {
                    match c {
                        Cmd::Reg(id, mods, vk, ack) => {
                            let r = RegisterHotKey(None, id, HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT, vk).map_err(|e| {
                                if e.code().0 as u32 & 0xFFFF == 1409 { RegErr::InUse } else { RegErr::Invalid }    // ERROR_HOTKEY_ALREADY_REGISTERED
                            });
                            let _ = ack.send(r);
                        }
                        Cmd::Unreg(id, ack) => { let _ = UnregisterHotKey(None, id); let _ = ack.send(()); }
                    }
                }
            } else if msg.message == WM_HOTKEY {
                let id = msg.wParam.0 as i32;
                if let Some(h) = HANDLER.get() { let h = *h; std::thread::spawn(move || h(id)); }   // never block this loop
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
        std::thread::Builder::new().name("hotkeys".into()).spawn(move || run(rx, rtx)).ok()?;
        let tid = rrx.recv_timeout(std::time::Duration::from_secs(5)).ok()?;
        Some((tid, Mutex::new(tx)))
    }).as_ref()
}

fn post(cmd: Cmd) -> bool {
    let Some((tid, tx)) = thread() else { return false };
    lock(tx).send(cmd).is_ok() && unsafe { PostThreadMessageW(*tid, WM_APP, WPARAM(0), LPARAM(0)).is_ok() }
}

pub fn register(id: i32, mods: u32, vk: u32) -> Result<(), RegErr> {
    let (tx, rx) = channel();
    if !post(Cmd::Reg(id, mods, vk, tx)) { return Err(RegErr::Invalid); }
    rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or(Err(RegErr::Invalid))
}

pub fn unregister(id: i32) {
    let (tx, rx) = channel();
    if post(Cmd::Unreg(id, tx)) { let _ = rx.recv_timeout(std::time::Duration::from_secs(2)); }
}

/// "Control+Alt+PageUp" (the format the settings page produces) -> (modifiers, virtual-key code).
pub fn parse_accel(accel: &str) -> Option<(u32, u32)> {
    let mut mods = 0u32;
    let mut vk = None;
    for part in accel.split('+') {
        let p = part.trim();
        if p.is_empty() { return None; }
        match p.to_ascii_lowercase().as_str() {
            "control" | "ctrl" | "commandorcontrol" | "cmdorctrl" => mods |= MOD_CONTROL.0,
            "alt" | "option" => mods |= MOD_ALT.0,
            "shift" => mods |= MOD_SHIFT.0,
            "super" | "meta" | "command" | "cmd" | "win" => mods |= MOD_WIN.0,
            _ => { if vk.is_some() { return None; } vk = Some(key_code(p)?); }
        }
    }
    vk.map(|k| (mods, k))
}

fn key_code(k: &str) -> Option<u32> {
    let l = k.to_ascii_lowercase();
    if l.len() == 1 {
        let c = l.as_bytes()[0];
        match c {
            b'a'..=b'z' => return Some(c.to_ascii_uppercase() as u32),
            b'0'..=b'9' => return Some(c as u32),
            b'-' => return Some(0xBD), b'=' => return Some(0xBB), b',' => return Some(0xBC), b'.' => return Some(0xBE),
            b'/' => return Some(0xBF), b';' => return Some(0xBA), b'\'' => return Some(0xDE), b'[' => return Some(0xDB),
            b']' => return Some(0xDD), b'\\' => return Some(0xDC), b'`' => return Some(0xC0),
            _ => return None,
        }
    }
    if let Some(n) = l.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) { if (1..=24).contains(&n) { return Some(0x70 + n - 1); } }
    if let Some(n) = l.strip_prefix("num").and_then(|n| n.parse::<u32>().ok()) { if n <= 9 { return Some(0x60 + n); } }
    Some(match l.as_str() {
        "pageup" => 0x21, "pagedown" => 0x22, "end" => 0x23, "home" => 0x24, "left" => 0x25, "up" => 0x26, "right" => 0x27, "down" => 0x28,
        "insert" => 0x2D, "delete" => 0x2E, "space" => 0x20, "backspace" => 0x08, "tab" => 0x09, "enter" | "return" => 0x0D,
        "escape" | "esc" => 0x1B, "capslock" => 0x14, "numlock" => 0x90, "scrolllock" => 0x91, "printscreen" => 0x2C,
        "numadd" => 0x6B, "numsub" => 0x6D, "nummult" => 0x6A, "numdiv" => 0x6F, "numdec" => 0x6E,
        "volumemute" => 0xAD, "volumedown" => 0xAE, "volumeup" => 0xAF,
        "medianexttrack" => 0xB0, "mediaprevioustrack" => 0xB1, "mediastop" => 0xB2, "mediaplaypause" => 0xB3,
        _ => return None,
    })
}
