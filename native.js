// Thin Win32 layer (via koffi): enumerate windows, find a process's window, post WM_APPCOMMAND.
const koffi = require('koffi');
const path = require('path');

const user32 = koffi.load('user32.dll');
const kernel32 = koffi.load('kernel32.dll');
const dwm = koffi.load('dwmapi.dll');
const shell32 = koffi.load('shell32.dll');

const EnumProc = koffi.proto('bool __stdcall EnumProc(void *hwnd, intptr_t lp)');
const EnumWindows = user32.func('bool __stdcall EnumWindows(EnumProc *cb, intptr_t lp)');
const IsWindowVisible = user32.func('bool __stdcall IsWindowVisible(void *h)');
const GetWindow = user32.func('void * __stdcall GetWindow(void *h, uint32 cmd)');
const GetWindowLongW = user32.func('int32 __stdcall GetWindowLongW(void *h, int idx)');
const GetWindowTextLengthW = user32.func('int __stdcall GetWindowTextLengthW(void *h)');
const GetWindowTextW = user32.func('int __stdcall GetWindowTextW(void *h, void *buf, int max)');
const GetWindowThreadProcessId = user32.func('uint32 __stdcall GetWindowThreadProcessId(void *h, _Out_ uint32 *pid)');
const PostMessageW = user32.func('bool __stdcall PostMessageW(void *h, uint32 msg, uintptr_t wp, intptr_t lp)');
const OpenProcess = kernel32.func('void * __stdcall OpenProcess(uint32 access, bool inherit, uint32 pid)');
const CloseHandle = kernel32.func('bool __stdcall CloseHandle(void *h)');
const advapi32 = koffi.load('advapi32.dll');
const OpenProcessToken = advapi32.func('bool __stdcall OpenProcessToken(void *h, uint32 access, _Out_ void **tok)');
const GetTokenInformation = advapi32.func('bool __stdcall GetTokenInformation(void *tok, int cls, _Out_ uint32 *info, uint32 len, _Out_ uint32 *ret)');
const IsUserAnAdmin = shell32.func('bool __stdcall IsUserAnAdmin()');
const QueryFullProcessImageNameW = kernel32.func('bool __stdcall QueryFullProcessImageNameW(void *h, uint32 flags, void *buf, _Inout_ uint32 *size)');
const DwmGetWindowAttribute = dwm.func('int32 __stdcall DwmGetWindowAttribute(void *h, uint32 attr, _Out_ int32 *v, uint32 size)');

const WM_APPCOMMAND = 0x0319;
const APPCOMMAND = { next: 11, prev: 12, stop: 13, play: 14 };
const SKIP_EXE = new Set(['applicationframehost.exe', 'textinputhost.exe', 'explorer.exe', 'searchhost.exe', 'startmenuexperiencehost.exe', 'shellexperiencehost.exe']);

function imagePath(pid, cache) {
  if (cache.has(pid)) return cache.get(pid);
  let p = null;
  const h = OpenProcess(0x1000 /* PROCESS_QUERY_LIMITED_INFORMATION */, false, pid);
  if (h) {
    const buf = Buffer.alloc(1040);
    const size = [520];
    if (QueryFullProcessImageNameW(h, 0, buf, size)) p = buf.toString('utf16le', 0, size[0] * 2);
    CloseHandle(h);
  }
  cache.set(pid, p);
  return p;
}

// All top-level windows (or only those of one program, when `only` is given: skips the title/DWM lookups for everything else).
function scan(only) {
  const out = [];
  const cache = new Map();
  EnumWindows((hwnd) => {
    try {
      const pid = [0];
      GetWindowThreadProcessId(hwnd, pid);
      const exe = imagePath(pid[0], cache);
      if (!exe || (only && path.basename(exe).toLowerCase() !== only)) return true;
      const len = GetWindowTextLengthW(hwnd);
      let title = '';
      if (len > 0) {
        const buf = Buffer.alloc((len + 1) * 2);
        GetWindowTextW(hwnd, buf, len + 1);
        title = buf.toString('utf16le', 0, len * 2);
      }
      const cloaked = [0];
      DwmGetWindowAttribute(hwnd, 14 /* DWMWA_CLOAKED */, cloaked, 4);
      out.push({
        hwnd, pid: pid[0], exe, title,
        base: path.basename(exe).toLowerCase(),
        visible: !!IsWindowVisible(hwnd),
        owned: !!GetWindow(hwnd, 4 /* GW_OWNER */),
        tool: !!(GetWindowLongW(hwnd, -20 /* GWL_EXSTYLE */) & 0x80),
        cloaked: cloaked[0] !== 0,
      });
    } catch (_) { /* ignore a single bad window */ }
    return true;
  }, 0);
  return out;
}

const isMain = (w) => w.visible && !w.owned && !w.tool && !w.cloaked && w.title;

// Running apps that have a real, visible window (for the "add app" picker).
function listApps() {
  const self = path.basename(process.execPath).toLowerCase();
  const apps = new Map();
  for (const w of scan()) {
    if (!isMain(w) || SKIP_EXE.has(w.base) || w.base === self) continue;
    if (!apps.has(w.base)) apps.set(w.base, { path: w.exe, exe: w.base, title: w.title });
  }
  return [...apps.values()];
}

function runningSet() {
  const s = new Set();
  for (const w of scan()) if (!w.owned && w.title) s.add(w.base);
  return s;
}

// Best window of a process: a visible main window first, then hidden ones (apps minimised to tray).
function findWindow(exeBase) {
  let best = null, bestRank = 99;
  for (const w of scan(exeBase)) {
    const rank = isMain(w) ? 0 : (!w.owned && w.title) ? 1 : !w.owned ? 2 : 3;
    if (rank < bestRank) { best = w; bestRank = rank; }
  }
  return best ? best.hwnd : null;
}

function sendAppCommand(hwnd, key) {
  return PostMessageW(hwnd, WM_APPCOMMAND, 0, APPCOMMAND[key] * 65536);
}

// ---- global media-key capture: low-level keyboard hook that swallows the keys before any other app sees them ----
const HookProc = koffi.proto('intptr_t __stdcall HookProc(int nCode, uintptr_t wParam, void *lParam)');
const SetWindowsHookExW = user32.func('void * __stdcall SetWindowsHookExW(int id, HookProc *fn, void *hMod, uint32 tid)');
const UnhookWindowsHookEx = user32.func('bool __stdcall UnhookWindowsHookEx(void *h)');
const CallNextHookEx = user32.func('intptr_t __stdcall CallNextHookEx(void *h, int nCode, uintptr_t wParam, void *lParam)');
const GetModuleHandleW = kernel32.func('void * __stdcall GetModuleHandleW(void *name)');
const SetWindowPos = user32.func('bool __stdcall SetWindowPos(intptr_t h, intptr_t after, int x, int y, int cx, int cy, uint32 flags)');
const SHQueryUserNotificationState = shell32.func('int32 __stdcall SHQueryUserNotificationState(_Out_ int32 *s)');
const EmptyWorkingSet = kernel32.func('bool __stdcall K32EmptyWorkingSet(void *h)');

const RegisterHotKey = user32.func('bool __stdcall RegisterHotKey(void *hwnd, int id, uint32 mods, uint32 vk)');
const UnregisterHotKey = user32.func('bool __stdcall UnregisterHotKey(void *hwnd, int id)');

const VK_KEY = { 0xB3: 'play', 0xB0: 'next', 0xB1: 'prev', 0xB2: 'stop' };
const VK_OF = { play: 0xB3, next: 0xB0, prev: 0xB1, stop: 0xB2 };
let hookCb = null, hookHandle = null, keyHandler = null, rehookTimer = null;
const held = new Set();

function onHook(nCode, wParam, lParam) {
  if (nCode === 0 && keyHandler) {
    try {
      const vk = koffi.decode(lParam, 'uint32');
      const id = VK_KEY[vk];
      if (id) {
        const w = Number(wParam);
        if (w === 0x100 || w === 0x104) {            // key down: fire once per physical press
          if (!held.has(vk)) { held.add(vk); const fn = keyHandler; setImmediate(() => fn(id)); }
        } else held.delete(vk);                       // key up
        return 1;                                     // swallow: nobody else gets this key
      }
    } catch (_) { /* fall through to the next hook */ }
  }
  return Number(CallNextHookEx(null, nCode, wParam, lParam));
}

function installHook() {
  if (!hookCb) hookCb = koffi.register(onHook, 'HookProc *');
  const h = SetWindowsHookExW(13 /* WH_KEYBOARD_LL */, hookCb, GetModuleHandleW(null), 0);
  if (!h) return false;
  const old = hookHandle; hookHandle = h;            // new hook first, then drop the old one: no gap, and we move to the front of the chain
  if (old) UnhookWindowsHookEx(old);
  return true;
}

function startCapture(fn) {
  keyHandler = fn; held.clear();
  if (!hookHandle && !installHook()) return false;
  if (!rehookTimer) rehookTimer = setInterval(() => { try { installHook(); } catch (_) {} }, 2000);
  return true;
}
function stopCapture() {
  keyHandler = null; held.clear();
  if (rehookTimer) { clearInterval(rehookTimer); rehookTimer = null; }
  if (hookHandle) { try { UnhookWindowsHookEx(hookHandle); } catch (_) {} hookHandle = null; }
}

// Hand idle memory pages back to Windows for the given processes (what Task Manager reports as memory).
function trimMemory(pids) {
  for (const pid of pids) {
    try { const h = OpenProcess(0x0500 /* SET_QUOTA | QUERY_INFORMATION */, false, pid); if (h) { EmptyWorkingSet(h); CloseHandle(h); } } catch (_) {}
  }
}

// Put a window (Electron native handle buffer) on top of every other topmost window, without activating it.
function forceTopmost(handleBuf) {
  const h = handleBuf.length >= 8 ? handleBuf.readBigInt64LE(0) : BigInt(handleBuf.readInt32LE(0));
  SetWindowPos(h, -1n /* HWND_TOPMOST */, 0, 0, 0, 0, 0x0053 /* NOSIZE | NOMOVE | NOACTIVATE | SHOWWINDOW */);
}

// True if the program runs elevated (as administrator) while Media Key Funnel does not: Windows then blocks most of what we send it.
// A normal process cannot open the token of an elevated one, which is the tell-tale used here.
function elevatedTarget(exeBase) {
  try {
    if (IsUserAnAdmin()) return false;
    let pid = 0;
    for (const w of scan(exeBase)) { pid = w.pid; break; }
    if (!pid) return false;
    const h = OpenProcess(0x1000 /* PROCESS_QUERY_LIMITED_INFORMATION */, false, pid);
    if (!h) return false;
    let elevated = false;
    const tok = [null];
    if (!OpenProcessToken(h, 0x8 /* TOKEN_QUERY */, tok)) elevated = true;
    else {
      const info = [0], ret = [0];
      if (GetTokenInformation(tok[0], 20 /* TokenElevation */, info, 4, ret)) elevated = info[0] !== 0;
      CloseHandle(tok[0]);
    }
    CloseHandle(h);
    return elevated;
  } catch (_) { return false; }
}

// True if some program already owns this media key as a global hotkey (RegisterHotKey), e.g. Electron's globalShortcut.
function hotkeyHeld(id) {
  const vk = VK_OF[id];
  if (!vk) return false;
  if (!RegisterHotKey(null, 0x7A01, 0x4000 /* MOD_NOREPEAT */, vk)) return true;
  UnregisterHotKey(null, 0x7A01);
  return false;
}

// Deliver the media key straight to ONE program's global-hotkey listener, without touching the keyboard (so no other app sees it).
// Chromium/Electron receive hotkeys as WM_HOTKEY on a hidden window of the app; the key to act on is read from lParam and the id
// only has to be a registered one (ids are handed out from 0 upward), so a single message triggers exactly one action.
function postHotkey(exeBase, id) {
  const vk = VK_OF[id];
  if (!vk) return 0;
  let n = 0;
  for (const w of scan(exeBase)) if (PostMessageW(w.hwnd, 0x0312 /* WM_HOTKEY */, 0, vk * 65536)) n++;
  return n;
}

// 3 = a Direct3D game is in EXCLUSIVE fullscreen (no ordinary window can be shown over it); 2 = borderless/other fullscreen app.
function notifyState() {
  const s = [0];
  return SHQueryUserNotificationState(s) === 0 ? s[0] : 0;
}

module.exports = { elevatedTarget, hotkeyHeld, postHotkey, notifyState, forceTopmost, listApps, runningSet, findWindow, sendAppCommand, startCapture, stopCapture, trimMemory };
