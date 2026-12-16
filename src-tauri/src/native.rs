//! Thin Win32 layer: enumerate windows, find a program's window, post WM_APPCOMMAND / WM_HOTKEY, icons, monitors.
use crate::util::wide;
use std::{collections::{HashMap, HashSet}, ffi::c_void, path::Path};
use windows::{
    core::{BOOL, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Gdi::{
                DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, GetObjectW, MonitorFromPoint, MonitorFromWindow, ReleaseDC, BITMAP, BITMAPINFO,
                BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
            },
        },
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::{
            Threading::{
                OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, 
                PROCESS_QUERY_LIMITED_INFORMATION
            },
        },
        UI::{
            HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT},
            Shell::{IsUserAnAdmin, SHGetFileInfoW, SHQueryUserNotificationState, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON},
            WindowsAndMessaging::{
                CreateIcon, DestroyIcon, EnumWindows, GetIconInfo, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
                GetWindowThreadProcessId, IsWindowVisible, PostMessageW, GWL_EXSTYLE, GW_OWNER, HICON, ICONINFO,
                WM_HOTKEY,
            },
        },
    },
};

// ---------------------------------------------------------------- the four media keys
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key { Play, Next, Prev, Stop }
impl Key {
    pub const ALL: [Key; 4] = [Key::Play, Key::Next, Key::Prev, Key::Stop];
    pub fn id(self) -> &'static str { match self { Key::Play => "play", Key::Next => "next", Key::Prev => "prev", Key::Stop => "stop" } }
    pub fn from_id(s: &str) -> Option<Key> { Key::ALL.into_iter().find(|k| k.id() == s) }
    pub fn label(self) -> &'static str {
        match self { Key::Play => "Play / Pause", Key::Next => "Next track", Key::Prev => "Previous track", Key::Stop => "Stop" }
    }
    pub fn vk(self) -> u32 { match self { Key::Play => 0xB3, Key::Next => 0xB0, Key::Prev => 0xB1, Key::Stop => 0xB2 } }
    pub fn from_vk(vk: u32) -> Option<Key> { Key::ALL.into_iter().find(|k| k.vk() == vk) }
    fn app_command(self) -> isize { match self { Key::Next => 11, Key::Prev => 12, Key::Stop => 13, Key::Play => 14 } }
}

// ---------------------------------------------------------------- windows & processes
pub fn hwnd(v: isize) -> HWND { HWND(v as *mut c_void) }

pub struct WinInfo {
    pub hwnd: isize,
    pub pid: u32,
    pub exe: String,
    pub title: String,
    pub base: String,
    pub visible: bool,
    pub owned: bool,
    pub tool: bool,
    pub cloaked: bool,
}

const SKIP_EXE: [&str; 6] = ["applicationframehost.exe", "textinputhost.exe", "explorer.exe", "searchhost.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe"];

fn image_path(pid: u32, cache: &mut HashMap<u32, Option<String>>) -> Option<String> {
    if let Some(p) = cache.get(&pid) { return p.clone(); }
    let mut out = None;
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = vec![0u16; 1040];
            let mut size = 1040u32;
            if QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut size).is_ok() {
                out = Some(String::from_utf16_lossy(&buf[..size as usize]));
            }
            let _ = CloseHandle(h);
        }
    }
    cache.insert(pid, out.clone());
    out
}

struct ScanCtx<'a> { out: Vec<WinInfo>, cache: HashMap<u32, Option<String>>, only: Option<&'a str> }

unsafe extern "system" fn scan_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let ctx = &mut *(lp.0 as *mut ScanCtx);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let Some(exe) = image_path(pid, &mut ctx.cache) else { return BOOL(1) };
    let base = Path::new(&exe).file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
    if let Some(only) = ctx.only { if base != only { return BOOL(1); } }
    let len = GetWindowTextLengthW(hwnd);
    let mut title = String::new();
    if len > 0 {
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, &mut buf);
        title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    }
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4);
    ctx.out.push(WinInfo {
        hwnd: hwnd.0 as isize,
        pid,
        exe,
        title,
        base,
        visible: IsWindowVisible(hwnd).as_bool(),
        owned: GetWindow(hwnd, GW_OWNER).map(|h| !h.0.is_null()).unwrap_or(false),
        tool: GetWindowLongW(hwnd, GWL_EXSTYLE) & 0x80 != 0,
        cloaked: cloaked != 0,
    });
    BOOL(1)
}

/// All top-level windows (or only those of one program, which skips the title/DWM lookups for everything else).
pub fn scan(only: Option<&str>) -> Vec<WinInfo> {
    let mut ctx = ScanCtx { out: vec![], cache: HashMap::new(), only };
    unsafe { let _ = EnumWindows(Some(scan_cb), LPARAM(&mut ctx as *mut ScanCtx as isize)); }
    ctx.out
}

fn is_main(w: &WinInfo) -> bool { w.visible && !w.owned && !w.tool && !w.cloaked && !w.title.is_empty() }

pub struct AppEntry { pub path: String, pub title: String }

/// Running apps with a real, visible window (for the "add app" picker).
pub fn list_apps() -> Vec<AppEntry> {
    let me = std::env::current_exe().ok().and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_lowercase())).unwrap_or_default();
    let mut seen = HashSet::new();
    let mut out = vec![];
    for w in scan(None) {
        if !is_main(&w) || SKIP_EXE.contains(&w.base.as_str()) || w.base == me { continue; }
        if seen.insert(w.base.clone()) { out.push(AppEntry { path: w.exe, title: w.title }); }
    }
    out
}

pub fn running_set() -> HashSet<String> {
    scan(None).into_iter().filter(|w| !w.owned && !w.title.is_empty()).map(|w| w.base).collect()
}

/// Best window of a process: a visible main window first, then hidden ones (apps minimised to the tray).
pub fn find_window(exe_base: &str) -> Option<isize> {
    let mut best: Option<(u8, isize)> = None;
    for w in scan(Some(exe_base)) {
        let rank = if is_main(&w) { 0 } else if !w.owned && !w.title.is_empty() { 1 } else if !w.owned { 2 } else { 3 };
        if best.map(|b| rank < b.0).unwrap_or(true) { best = Some((rank, w.hwnd)); }
    }
    best.map(|b| b.1)
}

pub fn send_app_command(h: isize, key: Key) -> bool {
    unsafe { PostMessageW(Some(hwnd(h)), 0x0319 /* WM_APPCOMMAND */, WPARAM(0), LPARAM(key.app_command() * 65536)).is_ok() }
}

/// True if the program runs elevated (as administrator) while this app does not: Windows then blocks most of what we send it.
/// A normal process cannot open the token of an elevated one, which is the tell-tale used here.
pub fn elevated_target(exe_base: &str) -> bool {
    unsafe {
        if IsUserAnAdmin().as_bool() { return false; }
        let Some(pid) = scan(Some(exe_base)).first().map(|w| w.pid) else { return false };
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut tok = HANDLE::default();
        let elevated = if OpenProcessToken(h, TOKEN_QUERY, &mut tok).is_err() {
            true
        } else {
            let mut info = TOKEN_ELEVATION::default();
            let mut ret = 0u32;
            let r = GetTokenInformation(tok, TokenElevation, Some(&mut info as *mut _ as *mut c_void), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut ret)
                .map(|_| info.TokenIsElevated != 0)
                .unwrap_or(false);
            let _ = CloseHandle(tok);
            r
        };
        let _ = CloseHandle(h);
        elevated
    }
}

/// True if some program already owns this media key as a global hotkey (RegisterHotKey), e.g. Electron's globalShortcut.
pub fn hotkey_held(key: Key) -> bool {
    unsafe {
        if RegisterHotKey(None, 0x7A01, MOD_NOREPEAT, key.vk()).is_err() { return true; }
        let _ = UnregisterHotKey(None, 0x7A01);
        false
    }
}

/// Deliver the media key straight to ONE program's global-hotkey listener, without touching the keyboard (so no other app sees it).
/// Chromium/Electron apps receive global hotkeys as WM_HOTKEY on a hidden window; the key is read from lParam and the id only has
/// to be a registered one, so a single message triggers exactly one action.
pub fn post_hotkey(exe_base: &str, key: Key) -> usize {
    let mut n = 0;
    for w in scan(Some(exe_base)) {
        if unsafe { PostMessageW(Some(hwnd(w.hwnd)), WM_HOTKEY, WPARAM(0), LPARAM((key.vk() as isize) * 65536)).is_ok() } { n += 1; }
    }
    n
}

/// 3 = a Direct3D game is in EXCLUSIVE fullscreen (no ordinary window can be shown over it); 2 = borderless/other fullscreen app.
pub fn notify_state() -> i32 { unsafe { SHQueryUserNotificationState().map(|s| s.0).unwrap_or(0) } }


/// Opt this process out of Windows' power throttling (EcoQoS), which can slow down programs that have no window in front.
pub fn no_power_throttling() {
    use windows::Win32::System::Threading::*;
    let state = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: 0 };
    unsafe {
        let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &state as *const _ as *const _, std::mem::size_of_val(&state) as u32);
    }
}

// ---------------------------------------------------------------- monitors
#[derive(Clone, Copy, Debug)]
pub struct Area { pub x: i32, pub y: i32, pub w: i32, pub h: i32, /** physical pixels per DIP */ pub dpi: f64 }

fn area_of(m: windows::Win32::Graphics::Gdi::HMONITOR) -> Area {
    unsafe {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let r = mi.rcWork;
        Area { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, dpi: dx.max(96) as f64 / 96.0 }
    }
}
pub fn work_area_at(x: i32, y: i32) -> Area { unsafe { area_of(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST)) } }
pub fn primary_work_area() -> Area { unsafe { area_of(MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)) } }
pub fn work_area_of_window(h: isize) -> Area { unsafe { area_of(MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONEAREST)) } }
pub fn window_dpi(h: isize) -> f64 { unsafe { GetDpiForWindow(hwnd(h)).max(96) as f64 / 96.0 } }

pub fn window_rect(h: isize) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd(h), &mut r).ok().map(|_| r) }
}

// ---------------------------------------------------------------- icons
fn hicon_rgba(icon: HICON) -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        let mut ii = ICONINFO::default();
        GetIconInfo(icon, &mut ii).ok()?;
        let mut bm = BITMAP::default();
        let got = GetObjectW(HGDIOBJ(ii.hbmColor.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void));
        let result = (|| {
            if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 { return None; }
            let (w, h) = (bm.bmWidth, bm.bmHeight);
            let hdc = GetDC(None);
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
            let mut px = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(hdc, ii.hbmColor, 0, h as u32, Some(px.as_mut_ptr() as *mut c_void), &mut bmi, DIB_RGB_COLORS);
            // Old-style icons carry no alpha channel: take transparency from the 1-bit mask instead.
            if lines != 0 && px.chunks_exact(4).all(|p| p[3] == 0) && !ii.hbmMask.is_invalid() {
                let mut mask = vec![0u8; (w * h * 4) as usize];
                let mut mi = bmi;
                let ml = GetDIBits(hdc, ii.hbmMask, 0, h as u32, Some(mask.as_mut_ptr() as *mut c_void), &mut mi, DIB_RGB_COLORS);
                for (p, m) in px.chunks_exact_mut(4).zip(mask.chunks_exact(4)) { p[3] = if ml != 0 && m[0] != 0 { 0 } else { 255 }; }
            }
            ReleaseDC(None, hdc);
            if lines == 0 { return None; }
            for p in px.chunks_exact_mut(4) { p.swap(0, 2); }      // BGRA -> RGBA
            Some((px, w as u32, h as u32))
        })();
        if !ii.hbmColor.is_invalid() { let _ = DeleteObject(HGDIOBJ(ii.hbmColor.0)); }
        if !ii.hbmMask.is_invalid() { let _ = DeleteObject(HGDIOBJ(ii.hbmMask.0)); }
        result
    }
}

pub fn encode_png(rgba: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let mut out = vec![];
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().ok()?;
    wr.write_image_data(rgba).ok()?;
    wr.finish().ok()?;
    Some(out)
}

pub fn decode_png(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => return None,
    };
    Some((rgba, info.width, info.height))
}

/// The program's icon (like Explorer shows it) as a PNG.
pub fn file_icon_png(path: &str) -> Option<Vec<u8>> {
    unsafe {
        let mut sfi = SHFILEINFOW::default();
        let p = wide(path);
        let r = SHGetFileInfoW(PCWSTR(p.as_ptr()), Default::default(), Some(&mut sfi), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
        if r == 0 || sfi.hIcon.is_invalid() { return None; }
        let rgba = hicon_rgba(sfi.hIcon);
        let _ = DestroyIcon(sfi.hIcon);
        let (px, w, h) = rgba?;
        encode_png(&px, w, h)
    }
}

/// An HICON from PNG bytes (taskbar buttons, balloon icon). Same method the window toolkit uses: 32-bit colour plus an empty AND mask.
pub fn hicon_from_png(bytes: &[u8]) -> Option<HICON> {
    let (rgba, w, h) = decode_png(bytes)?;
    let bgra: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    let and_mask = vec![0u8; (w as usize * h as usize).div_ceil(8)];
    unsafe { CreateIcon(None, w as i32, h as i32, 1, 32, and_mask.as_ptr(), bgra.as_ptr()).ok() }
}

/// True if this process asked Windows for raw keyboard input (which would blind its own keyboard hook while it is in front).
pub fn raw_keyboard_registered() -> bool {
    use windows::Win32::UI::Input::{GetRegisteredRawInputDevices, RAWINPUTDEVICE};
    let size = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
    let mut list = [RAWINPUTDEVICE::default(); 16];
    let mut count = list.len() as u32;
    let n = unsafe { GetRegisteredRawInputDevices(Some(list.as_mut_ptr()), &mut count, size) };
    n != u32::MAX && list.iter().take(n as usize).any(|d| d.usUsagePage == 0x01 && d.usUsage == 0x06)
}
