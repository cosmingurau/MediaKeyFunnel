//! Taskbar preview buttons (previous / play-pause / next / stop) and the window's message hook (button clicks, display changes).
use std::{cell::RefCell, sync::OnceLock};
use tauri::WebviewWindow;
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::{
            Shell::{DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, THBF_DISABLED, THBF_ENABLED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON},
            WindowsAndMessaging::{HICON, RegisterWindowMessageW, WM_COMMAND, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_SETTINGCHANGE},
        },
    },
};

const IDS: [&str; 4] = ["prev", "play", "next", "stop"];
const TIPS: [&str; 4] = ["Previous track", "Play / Pause", "Next track", "Stop"];
const ICONS: [&[u8]; 4] = [
    include_bytes!("../../assets/tb-prev.png"), include_bytes!("../../assets/tb-play.png"),
    include_bytes!("../../assets/tb-next.png"), include_bytes!("../../assets/tb-stop.png"),
];

static HICONS: OnceLock<[isize; 4]> = OnceLock::new();
static BUTTON_CREATED_MSG: OnceLock<u32> = OnceLock::new();

thread_local! {
    static LIST: RefCell<Option<ITaskbarList3>> = const { RefCell::new(None) };
    static ADDED_FOR: RefCell<isize> = const { RefCell::new(0) };
}

fn icons() -> &'static [isize; 4] {
    HICONS.get_or_init(|| {
        let mut out = [0isize; 4];
        for (i, b) in ICONS.iter().enumerate() { if let Some(h) = crate::native::hicon_from_png(b) { out[i] = h.0 as isize; } }
        out
    })
}

/// Runs on the window's own thread. Adds the buttons the first time for a window, updates them afterwards.
pub fn set_buttons(hwnd: isize, disabled: bool) -> bool {
    unsafe {
        let list = LIST.with(|l| {
            let mut l = l.borrow_mut();
            if l.is_none() {
                if let Ok(t) = CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER) {
                    if t.HrInit().is_ok() { *l = Some(t); }
                }
            }
            l.clone()
        });
        let Some(list) = list else { return false };
        let ic = icons();
        let mut buttons = [THUMBBUTTON::default(); 4];
        for (i, b) in buttons.iter_mut().enumerate() {
            b.dwMask = THB_ICON | THB_TOOLTIP | THB_FLAGS;
            b.iId = i as u32;
            b.hIcon = HICON(ic[i] as *mut _);
            b.dwFlags = if disabled { THBF_DISABLED } else { THBF_ENABLED };
            for (d, s) in b.szTip.iter_mut().zip(TIPS[i].encode_utf16()) { *d = s; }
        }
        let h = crate::native::hwnd(hwnd);
        let first = ADDED_FOR.with(|a| *a.borrow() != hwnd);
        let r = if first { list.ThumbBarAddButtons(h, &buttons) } else { list.ThumbBarUpdateButtons(h, &buttons) };
        if r.is_ok() { ADDED_FOR.with(|a| *a.borrow_mut() = hwnd); }
        r.is_ok()
    }
}

unsafe extern "system" fn subclass_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if msg == WM_COMMAND && (wp.0 >> 16) & 0xFFFF == 0x1800 /* THBN_CLICKED */ {
        if let Some(id) = IDS.get(wp.0 & 0xFFFF) { crate::app::press_key(id); }
    } else if BUTTON_CREATED_MSG.get().copied() == Some(msg) {
        // the taskbar button now exists: (re)apply the buttons
        ADDED_FOR.with(|a| *a.borrow_mut() = 0);
        crate::wm::apply_thumb_buttons(true);
    } else if msg == WM_DISPLAYCHANGE || msg == WM_DPICHANGED || (msg == WM_SETTINGCHANGE && wp.0 == 0x2F /* SPI_SETWORKAREA */) {
        crate::wm::on_display_changed();
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// Hook the window's messages (must run on the thread that owns the window).
pub fn attach(w: &WebviewWindow) {
    let Ok(h) = w.hwnd() else { return };
    let raw = h.0 as isize;
    let _ = w.run_on_main_thread(move || unsafe {
        BUTTON_CREATED_MSG.get_or_init(|| RegisterWindowMessageW(w!("TaskbarButtonCreated")));
        let _ = SetWindowSubclass(crate::native::hwnd(raw), Some(subclass_proc), 1, 0);
    });
    let _ = PCWSTR::null();
}
