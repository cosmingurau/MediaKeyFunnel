// Runs the low-level keyboard hook on its OWN thread, so a busy main thread can never make Windows
// time the hook out and let a media key leak through to other apps.
const { parentPort } = require('worker_threads');
const koffi = require('koffi');

const user32 = koffi.load('user32.dll');
const kernel32 = koffi.load('kernel32.dll');
const HookProc = koffi.proto('intptr_t __stdcall HookProc(int nCode, uintptr_t wParam, void *lParam)');
const SetWindowsHookExW = user32.func('void * __stdcall SetWindowsHookExW(int id, HookProc *fn, void *hMod, uint32 tid)');
const UnhookWindowsHookEx = user32.func('bool __stdcall UnhookWindowsHookEx(void *h)');
const CallNextHookEx = user32.func('intptr_t __stdcall CallNextHookEx(void *h, int nCode, uintptr_t wParam, void *lParam)');
const PeekMessageW = user32.func('bool __stdcall PeekMessageW(void *msg, void *hwnd, uint32 min, uint32 max, uint32 remove)');
const DispatchMessageW = user32.func('intptr_t __stdcall DispatchMessageW(void *msg)');
const MsgWaitForMultipleObjects = user32.func('uint32 __stdcall MsgWaitForMultipleObjects(uint32 n, void *h, bool all, uint32 ms, uint32 mask)');
const GetModuleHandleW = kernel32.func('void * __stdcall GetModuleHandleW(void *name)');

const VK_KEY = { 0xB3: 'play', 0xB0: 'next', 0xB1: 'prev', 0xB2: 'stop' };
const held = new Set();
let armed = false, hook = null, cb = null, wake = null, lastHook = 0;
const msg = Buffer.alloc(64);

function onHook(nCode, wParam, lParam) {
  if (nCode === 0 && armed) {
    try {
      const vk = koffi.decode(lParam, 'uint32');
      const key = VK_KEY[vk];
      if (key) {
        const w = Number(wParam);
        if (w === 0x100 || w === 0x104) {
          if (!held.has(vk)) {
            held.add(vk);
            parentPort.postMessage({ key, injected: !!(koffi.decode(lParam, 8, 'uint32') & 0x10) });
          }
        } else held.delete(vk);
        return 1; // swallow
      }
    } catch (_) { /* pass through */ }
  }
  return Number(CallNextHookEx(null, nCode, wParam, lParam));
}

function install() {
  if (!cb) cb = koffi.register(onHook, 'HookProc *');
  const h = SetWindowsHookExW(13, cb, GetModuleHandleW(null), 0);
  if (!h) return false;
  const old = hook; hook = h; lastHook = Date.now();   // new hook first, then drop the old one: no gap, and we stay at the front of the chain
  if (old) UnhookWindowsHookEx(old);
  return true;
}
function uninstall() { if (hook) { try { UnhookWindowsHookEx(hook); } catch (_) {} hook = null; } held.clear(); }

parentPort.on('message', (m) => {
  if (m.type === 'arm') {
    PeekMessageW(msg, null, 0, 0, 0);               // make sure this thread has a message queue
    armed = true; const ok = hook ? true : install();
    parentPort.postMessage({ armed: ok });
    if (wake) wake();
  } else if (m.type === 'disarm') { armed = false; uninstall(); parentPort.postMessage({ armed: false }); }
});

(async function pump() {
  for (;;) {
    if (!armed) { await new Promise((r) => { wake = r; }); wake = null; continue; }
    MsgWaitForMultipleObjects(0, null, false, 250, 0x4FF);   // hook callbacks are delivered while the thread is in here
    while (PeekMessageW(msg, null, 0, 0, 1)) DispatchMessageW(msg);
    if (Date.now() - lastHook > 500) { try { install(); } catch (_) {} }
    await new Promise((r) => setImmediate(r));               // let 'arm'/'disarm' messages in
  }
})();

parentPort.postMessage({ ready: true });
