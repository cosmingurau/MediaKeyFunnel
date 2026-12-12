const { app, BrowserWindow, Tray, Menu, globalShortcut, ipcMain, nativeImage, screen, dialog, Notification, shell } = require('electron');
const path = require('path');
const fs = require('fs');
const { spawn, execFile } = require('child_process');
const os = require('os');
const { pathToFileURL } = require('url');
const native = require('./native');
const Smtc = require('./smtc');
const Capture = require('./capture');

// Lean runtime: low-end memory profile, modest JS heap cap (a ceiling, not a reservation). (The GPU stays in its own process so it can recover from a display-driver reset.)
app.commandLine.appendSwitch('disable-features', 'HardwareMediaKeyHandling,MediaSessionService');
app.commandLine.appendSwitch('enable-low-end-device-mode');
app.commandLine.appendSwitch('js-flags', '--max-old-space-size=128');
app.setAppUserModelId('com.mediakeyfunnel.app');

if (!app.requestSingleInstanceLock()) { app.quit(); } else { start(); }

function start() {
  const KEYS = {
    MediaPlayPause:     { id: 'play', label: 'Play / Pause' },
    MediaNextTrack:     { id: 'next', label: 'Next track' },
    MediaPreviousTrack: { id: 'prev', label: 'Previous track' },
    MediaStop:          { id: 'stop', label: 'Stop' },
  };
  const ID2ACCEL = Object.fromEntries(Object.entries(KEYS).map(([a, k]) => [k.id, a]));
  const NICE = {
    chrome: 'Google Chrome', msedge: 'Microsoft Edge', firefox: 'Firefox', brave: 'Brave', opera: 'Opera',
    vivaldi: 'Vivaldi', spotify: 'Spotify', vlc: 'VLC', wmplayer: 'Windows Media Player', itunes: 'iTunes',
    musicbee: 'MusicBee', foobar2000: 'foobar2000', aimp: 'AIMP', winamp: 'Winamp', 'mpc-hc64': 'MPC-HC', mpv: 'mpv',
    potplayermini64: 'PotPlayer', tidal: 'TIDAL', youtubemusic: 'YouTube Music',
  };
  // Players with a documented command line that talks to the running instance.
  const CLI = {
    'musicbee.exe': { play: '/PlayPause', next: '/Next', prev: '/Previous', stop: '/Stop' },
    'foobar2000.exe': { play: '/playpause', next: '/next', prev: '/prev', stop: '/stop' },
  };
  // Apps that only listen to Windows' media session. A window message to them is unreliable and can leak to other apps.
  const SESSION_ONLY = new Set(['chrome.exe', 'msedge.exe', 'firefox.exe', 'brave.exe', 'opera.exe', 'vivaldi.exe', 'spotify.exe']);
  const ALIAS = { chrome: ['chrome'], msedge: ['msedge', 'edge'], firefox: ['firefox', '308046b0af4a39cb'], brave: ['brave'], opera: ['opera'], vivaldi: ['vivaldi'], spotify: ['spotify'] };
  const tokensFor = (t) => {
    const b = t.exe.replace(/\.exe$/, '');
    return [...new Set([b, t.name.toLowerCase().replace(/[^a-z0-9]/g, ''), ...(ALIAS[b] || [])])].filter((x) => x.length >= 3);
  };

  // Chromium/Electron apps (Feishin, Cider, TIDAL...) ignore media WM_APPCOMMAND messages: Windows then forwards them to
  // whatever media app was used last. So those apps get the media session, or their global hotkey, never a window message.
  const chromiumCache = new Map();
  const isChromium = (t) => {
    if (!t.path) return false;
    if (!chromiumCache.has(t.path)) {
      let v = false;
      try { const d = path.dirname(t.path); v = fs.existsSync(path.join(d, 'chrome_100_percent.pak')) || fs.existsSync(path.join(d, 'resources.pak')); } catch (_) {}
      chromiumCache.set(t.path, v);
    }
    return chromiumCache.get(t.path);
  };

  const FAIL = {
    nosession: { title: (n) => `${n} has nothing playing yet`, body: 'Start playback in it once, then the keys will control it.', msg: (n) => `${n} has no media session yet. Start playing in it once.` },
    deaf: { title: (n) => `${n} isn’t listening for media keys`, body: 'Enable its media session or global media hotkeys setting (restart it if needed), then try again.', msg: (n) => `${n} isn’t listening for media keys. Turn on its media session or global media hotkeys.` },
    smtcdown: { title: () => 'Media control helper unavailable', body: 'The Windows media-session helper (PowerShell) could not start. See the diagnostics log for details.', msg: (n) => `Can’t control ${n}: the media-session helper could not start.` },
    notrunning: { title: (n) => `${n} isn’t running`, body: 'Media keys go only to the chosen app, so nothing happened.', msg: (n) => `${n} isn’t running, so nothing happened` },
  };
  const SIZE = { w: 388, h: 636 };
  let scale = 1;           // < 1 on small screens: the whole page is zoomed down so the window still fits the work area
  const sizeNow = () => ({ w: Math.round(SIZE.w * scale), h: Math.round(SIZE.h * scale) });
  const fitScale = (wa) => Math.max(0.6, Math.min(1, (wa.height - 20) / SIZE.h, (wa.width - 20) / SIZE.w));
  const DEFAULT_HOTKEY = 'Control+Alt+PageUp';
  const KOFI_URL = 'https://ko-fi.com/cosmingurau';
  const asset = (f) => path.join(__dirname, 'assets', f);
  const cfgPath = path.join(app.getPath('userData'), 'config.json');
  const logPath = path.join(app.getPath('userData'), 'funnel.log');
  const exePath = process.env.PORTABLE_EXECUTABLE_FILE || process.execPath;
  const LOGIN_ARGS = ['--hidden'];
  const PORTABLE = !!process.env.PORTABLE_EXECUTABLE_FILE;
  const iconsDir = path.join(app.getPath('userData'), 'icons');

  const log = (msg) => {
    try {
      fs.mkdirSync(path.dirname(logPath), { recursive: true });
      try {
        if (fs.statSync(logPath).size > 200000) {              // keep the previous log instead of wiping it
          const old = path.join(path.dirname(logPath), 'funnel.old.log');
          try { fs.unlinkSync(old); } catch (_) {}
          fs.renameSync(logPath, old);
        }
      } catch (_) {}
      fs.appendFileSync(logPath, `${new Date().toISOString()}  ${msg}\n`);
    } catch (_) {}
  };
  // A tray app must never show Electron's modal "A JavaScript error occurred" box: log instead.
  process.on('uncaughtException', (e) => log('uncaught exception: ' + ((e && e.stack) || e)));
  process.on('unhandledRejection', (e) => log('unhandled rejection: ' + ((e && e.stack) || e)));

  const DEFAULTS = { targets: [], activeId: null, enabled: true, hotkey: DEFAULT_HOTKEY, overlay: true, sound: false, speak: false, onlyRunning: true, hideOnLaunch: false, autostartPath: '' };
  // App icons live as small PNG files next to the config (not inside it), so the config stays tiny and the UI only gets file URLs.
  const iconUrls = new Map();
  const iconFile = (id) => path.join(iconsDir, `${String(id).replace(/[^\w-]/g, '_')}.png`);
  function sanitize(c) {
    const o = { ...DEFAULTS, ...(c && typeof c === 'object' && !Array.isArray(c) ? c : {}) };
    const seen = new Set();
    o.targets = (Array.isArray(o.targets) ? o.targets : [])
      .filter((t) => t && typeof t.id === 'string' && typeof t.exe === 'string' && t.exe && !seen.has(t.id) && seen.add(t.id))
      .map((t) => ({ ...t, name: typeof t.name === 'string' && t.name ? t.name : t.exe, path: typeof t.path === 'string' ? t.path : '' }));
    if (typeof o.activeId !== 'string') o.activeId = null;
    if (typeof o.hotkey !== 'string' || !o.hotkey) o.hotkey = DEFAULT_HOTKEY;
    if (typeof o.autostartPath !== 'string') o.autostartPath = '';
    return o;
  }
  let cfg = sanitize(null), cfgNeedsSave = false;
  {
    let raw = null, from = '';
    for (const f of [cfgPath, cfgPath + '.bak']) {
      try { const j = JSON.parse(fs.readFileSync(f, 'utf8')); if (j && typeof j === 'object' && !Array.isArray(j)) { raw = j; from = f; break; } } catch (_) {}
    }
    if (from && from !== cfgPath) { log('config.json unreadable: restored from backup'); cfgNeedsSave = true; }
    cfg = sanitize(raw);
    // Older versions kept icons inside config.json as data URLs: move them out into files.
    for (const t of cfg.targets) {
      if (typeof t.icon === 'string' && /^data:image\/\w+;base64,/.test(t.icon)) {
        try { fs.mkdirSync(iconsDir, { recursive: true }); fs.writeFileSync(iconFile(t.id), Buffer.from(t.icon.split(',')[1], 'base64')); } catch (_) {}
        cfgNeedsSave = true;
      }
      if ('icon' in t) { delete t.icon; cfgNeedsSave = true; }
      try { if (fs.existsSync(iconFile(t.id))) iconUrls.set(t.id, pathToFileURL(iconFile(t.id)).href); } catch (_) {}
    }
  }
  // Atomic save: write a temp file, keep the last good copy as .bak, then swap it in (a crash can no longer leave a half-written config).
  const save = () => {
    try {
      fs.mkdirSync(path.dirname(cfgPath), { recursive: true });
      const data = JSON.stringify(cfg, null, 2), tmp = cfgPath + '.tmp';
      fs.writeFileSync(tmp, data);
      try { JSON.parse(fs.readFileSync(cfgPath, 'utf8')); fs.copyFileSync(cfgPath, cfgPath + '.bak'); } catch (_) {}
      try { fs.renameSync(tmp, cfgPath); } catch (_) { fs.writeFileSync(cfgPath, data); try { fs.unlinkSync(tmp); } catch (__) {} }
    } catch (_) {}
  };
  if (cfgNeedsSave) save();
  async function fetchIcon(id, p) {
    try {
      const img = await app.getFileIcon(p, { size: 'large' });
      fs.mkdirSync(iconsDir, { recursive: true });
      fs.writeFileSync(iconFile(id), img.toPNG());
      iconUrls.set(id, pathToFileURL(iconFile(id)).href);
      return true;
    } catch (_) { return false; }
  }
  async function ensureIcons() {                      // self-heal: any app whose icon file is missing gets it fetched again
    let n = 0;
    for (const t of cfg.targets) if (!iconUrls.has(t.id) && t.path && await fetchIcon(t.id, t.path)) n++;
    return n;
  }

  const smtc = new Smtc(app.getPath('userData'));
  const capture = new Capture((id, injected) => onKey(ID2ACCEL[id], injected), log);
  let win = null, tray = null, ov = null, ovReady = false, ovPending = null, ovHideT = null, ovDestroyT = null, ovTopT = null;
  let cycleAccel = null, recordingHotkey = false, hotkeyError = '', lastCycle = 0;
  let taskbarMode = false;   // true after the Minimize button: lives in the taskbar, no auto-hide, until the X is used
  let modalOpen = false, lastHide = 0, registerFailed = [], captureMode = 'off';
  let running = new Set();
  const lastFire = {}, lastNotice = { t: 0 };
  let elevCache = { exe: null, v: false, t: 0 };
  const targetElevated = () => {
    const t = active();
    if (!t) return false;
    const now = Date.now();
    if (elevCache.exe !== t.exe || now - elevCache.t > 4000) elevCache = { exe: t.exe, v: native.elevatedTarget(t.exe), t: now };
    return elevCache.v;
  };

  const active = () => cfg.targets.find((t) => t.id === cfg.activeId) || null;
  // "Start with Windows": a Task Scheduler logon task starts the app right after sign-in; plain "Run at sign-in" entries are held back
  // by Windows' startup-app delay (tens of seconds). If the task can't be created, the normal sign-in entry is used instead.
  const TASK = 'Media Key Funnel';
  const loginItem = (on) => { try { app.setLoginItemSettings({ openAtLogin: !!on, path: exePath, args: LOGIN_ARGS }); } catch (_) {} };
  const schtasks = (args) => new Promise((res) => execFile('schtasks.exe', args, { windowsHide: true, timeout: 15000 }, (err, so, se) => res({ ok: !err, out: `${so || ''}${se || ''}`.trim() })));
  const xmlEsc = (v) => String(v).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  function taskXml() {
    const user = xmlEsc(`${process.env.USERDOMAIN || os.hostname()}\\${os.userInfo().username}`);
    return `<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Media Key Funnel when you sign in.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>${user}</UserId><Delay>PT3S</Delay></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>${user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable><AllowHardTerminate>true</AllowHardTerminate>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority><Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>${xmlEsc(exePath)}</Command><Arguments>${LOGIN_ARGS.join(' ')}</Arguments></Exec></Actions>
</Task>`;
  }
  let autostartOn = false;
  try { autostartOn = app.getLoginItemSettings({ path: exePath, args: LOGIN_ARGS }).openAtLogin; } catch (_) {}
  const autostart = () => autostartOn;
  // At startup: learn whether the sign-in task (or the fallback entry) really exists, and repair a task whose program has been moved or deleted.
  async function syncAutostart() {
    const q = await schtasks(['/Query', '/TN', TASK]);
    let loginOn = false; try { loginOn = app.getLoginItemSettings({ path: exePath, args: LOGIN_ARGS }).openAtLogin; } catch (_) {}
    autostartOn = q.ok || loginOn;
    const stale = autostartOn && cfg.autostartPath && cfg.autostartPath !== exePath && !fs.existsSync(cfg.autostartPath);
    if (stale) { log(`autostart pointed at a missing file (${cfg.autostartPath}): re-registering for this copy`); await setAutostart(true); }
  }
  const refreshRunning = () => { try { running = native.runningSet(); } catch (_) {} };
  const winAlive = () => win && !win.isDestroyed();

  // ---- taskbar preview media buttons (prev / play-pause / next / stop), only present while the window lives in the taskbar ----
  let thumbDisabled = null;
  const thumbIcon = (k) => nativeImage.createFromPath(asset(`tb-${k}.png`));
  function applyThumbButtons(force) {
    if (!winAlive()) return;
    const disabled = !active();
    if (!force && disabled === thumbDisabled) return;
    let ok = false;
    try {
      ok = win.setThumbarButtons(['prev', 'play', 'next', 'stop'].map((id) => ({
        tooltip: KEYS[ID2ACCEL[id]].label, icon: thumbIcon(id), flags: disabled ? ['disabled'] : [], click: () => pressKey(id),
      })));
    } catch (e) { log('taskbar buttons error: ' + e.message); }
    thumbDisabled = disabled;
    log(`taskbar buttons: ${ok ? 'set' : 'refused'}${disabled ? ' (disabled, no app chosen)' : ''}`);
  }
  // Windows can silently ignore the buttons until the taskbar button is fully there (and Electron still reports success),
  // so they are applied right away and again shortly after.
  function ensureThumbButtons() {
    applyThumbButtons(true);
    for (const ms of [400, 1500]) setTimeout(() => { if (winAlive() && taskbarMode) applyThumbButtons(true); }, ms);
  }
  // A click on an on-screen media key (window or taskbar preview): same route as the physical key, even while the funnel is paused.
  function pressKey(id) {
    if (!ID2ACCEL[id] || !active()) return;
    const paused = !cfg.enabled;
    onKey(ID2ACCEL[id], false).finally(() => { if (paused) syncHelper(); });   // a paused funnel keeps no helper running afterwards
  }

  function state() {
    return {
      targets: cfg.targets.map((t) => ({ ...t, icon: iconUrls.get(t.id) || '', running: running.has(t.exe) })),
      activeId: cfg.activeId, enabled: cfg.enabled, autostart: autostart(),
      blocked: registerFailed, version: app.getVersion(),
      hotkey: cfg.hotkey, hotkeyDefault: DEFAULT_HOTKEY, hotkeyError, overlay: cfg.overlay !== false, sound: !!cfg.sound, speak: !!cfg.speak,
    onlyRunning: cfg.onlyRunning !== false, hideOnLaunch: !!cfg.hideOnLaunch, elevated: targetElevated(),
    };
  }
  let lastPushed = '';
  const push = () => { if (winAlive()) { const st = state(); lastPushed = JSON.stringify(st); win.webContents.send('state', st); if (taskbarMode) applyThumbButtons(); } refreshTray(); };
  // The periodic refresh only bothers the page when something actually changed (no needless IPC and list rebuilds).
  const pushIfChanged = () => {
    if (!winAlive()) return;
    const st = state(), j = JSON.stringify(st);
    if (j === lastPushed) return;
    lastPushed = j; win.webContents.send('state', st); if (taskbarMode) applyThumbButtons(); refreshTray();
  };

  // ---- memory: give idle pages back to Windows (cosmetic and real: they re-fault only if needed) ----
  function trim() {
    if (winAlive() && win.isVisible()) return;
    try {
      const pids = app.getAppMetrics().map((m) => m.pid);
      if (smtc.proc && smtc.proc.pid) pids.push(smtc.proc.pid);
      native.trimMemory(pids);
    } catch (_) {}
  }

  // ---- key funnel --------------------------------------------------------
  // The media-session helper (PowerShell) costs memory, so it only runs while the chosen app needs it.
  function syncHelper() {
    const t = active();
    if (cfg.enabled && t && !CLI[t.exe]) smtc.start(); else smtc.stop();
  }

  async function doApplyShortcuts() {
    for (const accel of Object.keys(KEYS)) { try { globalShortcut.unregister(accel); } catch (_) {} }
    registerFailed = [];
    syncHelper();
    if (!(cfg.enabled && active())) { capture.stop(); captureMode = 'off'; return; }
    const mode = await capture.start();
    if (mode) { captureMode = mode; log(`capture: ${mode}`); return; }
    captureMode = 'hotkey fallback';
    log('capture: hotkey fallback (hook unavailable)');
    for (const accel of Object.keys(KEYS)) {
      let ok = false;
      try { ok = globalShortcut.register(accel, () => onKey(accel, false)); } catch (_) {}
      if (!ok) registerFailed.push(KEYS[accel].label);
    }
  }
  // One run at a time; a burst of requests collapses into a single follow-up run (it reads the latest config anyway).
  let applyChain = Promise.resolve(), applyQueued = false;
  function applyShortcuts() {
    if (applyQueued) return applyChain;
    applyQueued = true;
    applyChain = applyChain.catch(() => {}).then(() => { applyQueued = false; return doApplyShortcuts(); });
    return applyChain;
  }
  const refresh = () => applyShortcuts().then(push, push);
  capture.onLost = () => { log('hook worker lost, re-arming'); refresh(); };
  capture.onUpgrade = (label) => { captureMode = label; log(`capture: ${label}`); push(); };

  // Switch the active app.
  function activate(id) {
    cfg.activeId = id; cfg.enabled = true; save();
    refresh();
  }

  function notify(title, body) {
    if (Date.now() - lastNotice.t < 4000) return;
    lastNotice.t = Date.now();
    // Toasts need the installed app's Start Menu identity. The portable build (or a failed toast) uses the tray balloon, which doesn't.
    const balloon = () => { try { if (tray && !tray.isDestroyed()) tray.displayBalloon({ title, content: body, iconType: 'custom', icon: nativeImage.createFromPath(asset('icon.png')), noSound: true, respectQuietTime: true }); } catch (_) {} };
    if (PORTABLE || !Notification.isSupported()) { balloon(); return; }
    try { const n = new Notification({ title, body, icon: asset('icon.png'), silent: true }); n.on('failed', balloon); n.show(); } catch (_) { balloon(); }
  }

  async function onKey(accel, injected) {
    const key = KEYS[accel], t = active();
    if (!key || !t) return;
    const now = Date.now();
    if (now - (lastFire[key.id] || 0) < 150) return;
    lastFire[key.id] = now;
    let via = '', reason = '', hwnd, detail = injected ? 'injected-by-software ' : '';
    const win_ = () => { if (hwnd === undefined) hwnd = native.findWindow(t.exe); return hwnd; };   // looked up only when a route needs it
    try {
      const cli = CLI[t.exe];
      if (cli && t.path) {
        if (win_()) {
          const child = spawn(t.path, [cli[key.id]], { detached: true, stdio: 'ignore', windowsHide: true });
          child.on('error', () => {}); child.unref();
          via = 'command line';
        } else reason = 'notrunning';
      } else {
        const r = await smtc.send(key.id, tokensFor(t));
        detail += `sessions=[${(r.sessions || []).join(', ')}]${r.error ? ' err=' + r.error : ''}${r.unavailable ? ' smtc-unavailable' : ''}${r.timeout ? ' smtc-slow' : ''}`;
        if (r.via) via = 'media session';                       // matched: never also send anything else
        else if (r.timeout) via = 'media session';              // command may still land; a second one would double it
        else if (isChromium(t) && !SESSION_ONLY.has(t.exe)) {
          // No media session. Apps like this often listen for the media keys as a global hotkey instead. Hand the key to that
          // app's own hotkey listener directly: no keystroke is replayed, so no other app can react to it.
          const hw = win_();
          const held = !!hw && /^keyboard hook/.test(captureMode) && native.hotkeyHeld(key.id);
          const posted = held ? native.postHotkey(t.exe, key.id) : 0;
          detail += ` chromium=yes hotkeyHeld=${held} posted=${posted}`;
          if (posted > 0) via = 'global hotkey';
          else reason = hw ? 'deaf' : 'notrunning';
        }
        else if (!SESSION_ONLY.has(t.exe) && win_() && native.sendAppCommand(win_(), key.id)) via = 'window message';
        else if (r.unavailable) reason = win_() ? 'smtcdown' : 'notrunning';
        else reason = win_() || (r.sessions && r.sessions.length) ? 'nosession' : 'notrunning';
      }
    } catch (e) { detail += ' exception=' + (e && e.message); reason = reason || 'notrunning'; }
    const ok = !!via;
    log(`${key.label} [${captureMode}] -> ${t.name} (${t.exe}) window=${hwnd === undefined ? 'skipped' : hwnd ? 'found' : 'none'} via=${via || 'NONE:' + reason} ${detail}`);
    const f = FAIL[reason] || FAIL.notrunning, msg = f.msg(t.name);
    if (!ok) notify(f.title(t.name), f.body);
    if (winAlive()) win.webContents.send('key', { key: key.id, label: key.label, ok, via, msg, target: t.name });
  }

  // ---- cycle hotkey + overlay -------------------------------------------
  function registerCycle(accel) {
    if (cycleAccel) { try { globalShortcut.unregister(cycleAccel); } catch (_) {} cycleAccel = null; }
    if (!accel) return { ok: true };
    let ok = false;
    try { ok = globalShortcut.register(accel, cycleTarget); } catch (_) { return { ok: false, error: 'That shortcut isn’t valid.' }; }
    if (!ok) return { ok: false, error: 'Another app already uses that shortcut.' };
    cycleAccel = accel;
    return { ok: true };
  }

  function cycleTarget() {
    const now = Date.now();
    if (now - lastCycle < 250) return;           // swallow auto-repeat
    lastCycle = now;
    if (!cfg.targets.length) return;
    const only = cfg.onlyRunning !== false;
    if (only) refreshRunning();
    const pool = only ? cfg.targets.filter((t) => running.has(t.exe) || t.id === cfg.activeId) : cfg.targets;
    const n = pool.length;
    if (!n) return;
    const i = pool.findIndex((t) => t.id === cfg.activeId);
    const next = pool[(i + 1) % n];
    const changed = next.id !== cfg.activeId, wasOff = !cfg.enabled;
    if (changed || wasOff) activate(next.id);
    log(`hotkey ${cfg.hotkey}: -> ${next.name}${only ? ' (running apps only)' : ''}`);
    if (changed || wasOff) showOverlay(next, (i + 1) % n, n, false);
  }

  function showOverlay(t, idx, total, force) {
    let st = 0; try { st = native.notifyState(); } catch (_) {}
    const exclusive = st === 3;                       // exclusive fullscreen: no window can be drawn over the game
    const visual = !!force || cfg.overlay !== false;
    const chime = !!cfg.sound || (exclusive && !force);
    log(`overlay: notifyState=${st}${exclusive ? ' (exclusive fullscreen)' : ''} visual=${visual} chime=${chime} speak=${!!cfg.speak}`);
    const speak = !!cfg.speak;
    if (!visual && !chime && !speak) return;
    ovPending = { name: t.name, icon: iconUrls.get(t.id) || '', idx, total, visual, chime, speak };
    if (!ov || ov.isDestroyed()) {
      const w = new BrowserWindow({
        width: 560, height: 132, show: false, frame: false, transparent: true, resizable: false, skipTaskbar: true,
        focusable: false, alwaysOnTop: true, hasShadow: false, fullscreenable: false, maximizable: false,
        webPreferences: { preload: path.join(__dirname, 'overlay-preload.js'), contextIsolation: true, nodeIntegration: false, spellcheck: false, backgroundThrottling: false, autoplayPolicy: 'no-user-gesture-required' },
      });
      ov = w; ovReady = false;
      w.setIgnoreMouseEvents(true);                      // click-through, never steals focus
      w.setAlwaysOnTop(true, 'screen-saver');
      w.on('closed', () => { if (ov === w) { ov = null; ovReady = false; } });
      w.loadFile(path.join(__dirname, 'renderer', 'overlay.html'));
      w.webContents.once('did-finish-load', () => { ovReady = true; flushOverlay(); });
    } else if (ovReady) flushOverlay();
  }

  function flushOverlay() {
    if (!ov || ov.isDestroyed() || !ovReady || !ovPending) return;
    const p = ovPending; ovPending = null;
    clearTimeout(ovHideT); clearTimeout(ovDestroyT); clearInterval(ovTopT);
    if (p.visual) {
      const wa = screen.getDisplayNearestPoint(screen.getCursorScreenPoint()).workArea;
      const W = 560, H = 132;
      ov.setBounds({ x: wa.x + wa.width - W, y: wa.y + wa.height - H, width: W, height: H });   // bottom-right corner
      ov.showInactive();
      // Keep the overlay at the very top of the topmost stack while visible: games that re-assert their own
      // topmost state would otherwise cover it. (Exclusive fullscreen cannot be overlaid by any window.)
      const handle = ov.getNativeWindowHandle();
      const bump = () => { if (ov && !ov.isDestroyed()) { try { native.forceTopmost(handle); ov.moveTop(); } catch (_) {} } };
      bump(); let n = 0;
      ovTopT = setInterval(() => { bump(); if (++n > 20) clearInterval(ovTopT); }, 110);
      ovHideT = setTimeout(() => { clearInterval(ovTopT); if (ov && !ov.isDestroyed()) ov.hide(); }, 2150);
    }
    ov.webContents.send('overlay', p);
    ovDestroyT = setTimeout(() => { if (ov && !ov.isDestroyed()) { ov.destroy(); setTimeout(trim, 1500); } }, 20000);   // kept warm briefly so repeat switches are instant
  }

  // ---- window: created on demand, destroyed when hidden (no idle renderer) ----
  function createWindow(inTaskbar) {
    const w = new BrowserWindow({
      width: sizeNow().w, height: sizeNow().h, show: false, frame: false, transparent: true, resizable: false,
      skipTaskbar: !inTaskbar, hasShadow: false, fullscreenable: false, maximizable: false, icon: asset('icon.png'),
      webPreferences: { preload: path.join(__dirname, 'preload.js'), contextIsolation: true, nodeIntegration: false, spellcheck: false },
    });
    win = w; thumbDisabled = null; lastPushed = '';
    w.removeMenu();
    w.on('resize', fixSize); w.on('restore', fixSize);
    w.webContents.on('render-process-gone', () => setTimeout(() => { if (!w.isDestroyed()) w.webContents.reload(); }, 300));
    w.webContents.on('did-finish-load', () => { try { w.webContents.setZoomFactor(scale); } catch (_) {} });   // also after a reload
    w.loadFile(path.join(__dirname, 'renderer', 'index.html'));
    w.on('blur', () => { if (!modalOpen && !taskbarMode && !w.isDestroyed() && !w.webContents.isDevToolsOpened()) w.hide(); });
    w.on('hide', () => {
      lastHide = Date.now();
      setTimeout(() => { if (!w.isDestroyed() && !taskbarMode && !w.isMinimized() && !w.isVisible()) { w.destroy(); setTimeout(trim, 1500); } }, 500);
    });
    w.on('closed', () => {
      taskbarMode = false;
      if (win === w) win = null;
      if (recordingHotkey) { recordingHotkey = false; registerCycle(cfg.hotkey); }
    });
    return w;
  }

  // The window has one fixed size (scaled down only when the screen is too small). If Windows ever changes it
  // (display scaling settling after sign-in, a restore), put it back.
  function fixSize() {
    if (!winAlive() || win.isMinimized() || win.isMaximized()) return;
    const [cw, ch] = win.getSize(), want = sizeNow();
    if (Math.abs(cw - want.w) <= 4 && Math.abs(ch - want.h) <= 4) return;
    log(`window size ${cw}x${ch} -> ${want.w}x${want.h}`);
    win.setSize(want.w, want.h);
    if (!taskbarMode) placeWindow();
  }

  // Small screens (e.g. a 1366x768 laptop at 125-150% scaling): zoom the page down so the whole window fits the work area.
  function applyScale(wa) {
    if (!winAlive() || win.isMinimized() || win.isMaximized()) return;
    scale = fitScale(wa);
    try { win.webContents.setZoomFactor(scale); } catch (_) {}
    const want = sizeNow(), [cw, ch] = win.getSize();
    if (cw !== want.w || ch !== want.h) win.setSize(want.w, want.h);
  }
  function keepOnScreen() {
    if (!winAlive() || win.isMinimized()) return;
    const b = win.getBounds(), wa = screen.getDisplayMatching(b).workArea;
    const x = Math.max(wa.x, Math.min(b.x, wa.x + wa.width - b.width)), y = Math.max(wa.y, Math.min(b.y, wa.y + wa.height - b.height));
    if (x !== b.x || y !== b.y) win.setPosition(x, y);
  }

  function placeWindow() {
    const tb = tray ? tray.getBounds() : null;
    const known = !!tb && tb.width > 0 && tb.height > 0;          // right after sign-in the taskbar may not have given the tray icon a position yet
    const wa = (known ? screen.getDisplayNearestPoint({ x: tb.x, y: tb.y }) : screen.getPrimaryDisplay()).workArea;
    applyScale(wa);
    const [w, h] = win.getSize();
    const gap = 10;
    let x = known ? Math.round(tb.x + tb.width / 2 - w / 2) : wa.x + wa.width - w - gap;
    x = Math.max(wa.x + gap, Math.min(x, wa.x + wa.width - w - gap));
    const bottom = !known || tb.y > wa.y + wa.height / 2;
    const y = bottom ? wa.y + wa.height - h - gap : wa.y + gap;
    win.setPosition(x, Math.max(wa.y, y));
  }

  function reveal() {
    if (!winAlive()) return;
    if (win.isMinimized()) win.restore();
    if (!taskbarMode) placeWindow();                 // in taskbar mode the window stays where the user left it
    win.show(); win.focus();
    win.webContents.send('state', state());
    win.webContents.send('shown');
  }
  function showWindow() {
    refreshRunning();
    if (winAlive()) { reveal(); return; }
    createWindow().webContents.once('did-finish-load', reveal);
  }
  // Taskbar mode: the window gets a taskbar button (plus preview media buttons) and no longer hides when it loses focus.
  function enterTaskbarMode() {                      // from the tray-style window (Minimize button)
    taskbarMode = true;
    if (!winAlive()) return;
    win.setSkipTaskbar(false);
    ensureThumbButtons();                            // after setSkipTaskbar: toggling it drops the thumbnail toolbar
  }
  function launchInTaskbar(minimized) {              // the window is born with its taskbar button: nothing to toggle
    taskbarMode = true;
    const w = createWindow(true);
    let done = false;
    const go = () => {
      if (done || !winAlive()) return; done = true;
      placeWindow();
      if (!minimized) reveal();
      else {
        // Let it paint once before minimising: a window minimised before its first frame has no taskbar preview
        // and comes back at the wrong size.
        w.showInactive();
        setTimeout(() => { if (winAlive()) w.minimize(); }, 700);
      }
      ensureThumbButtons();
    };
    w.once('ready-to-show', go);
    w.webContents.once('did-finish-load', () => setTimeout(go, 400));   // safety net if ready-to-show never comes
  }
  function hideToTray() {            // leaves taskbar mode: back to the tray-only, hide-on-blur behaviour
    taskbarMode = false;
    if (!winAlive()) return;
    try { win.setSkipTaskbar(true); } catch (_) {}
    win.hide();
  }
  const toggleWindow = () => {
    if (winAlive() && win.isMinimized()) showWindow();
    else if (winAlive() && win.isVisible()) hideToTray();
    else if (Date.now() - lastHide > 250) showWindow();
  };

  // ---- tray --------------------------------------------------------------
  function buildMenu() {
    const t = active();
    return Menu.buildFromTemplate([
      { label: 'Media Key Funnel', enabled: false, icon: nativeImage.createFromPath(asset('tray-on.png')).resize({ width: 16, height: 16 }) },
      { type: 'separator' },
      { label: cfg.targets.length ? 'Send media keys to' : 'No apps yet — add one in the window', enabled: false },
      ...cfg.targets.map((x) => {
        let icon; try { if (iconUrls.has(x.id)) icon = nativeImage.createFromPath(iconFile(x.id)).resize({ width: 16, height: 16 }); } catch (_) {}
        return {
          label: x.name + (running.has(x.exe) ? '' : '  (not running)'), type: 'radio', checked: x.id === cfg.activeId, icon,
          click: () => activate(x.id),
        };
      }),
      { type: 'separator' },
      { label: 'Funnel enabled', type: 'checkbox', checked: cfg.enabled, enabled: !!t, click: (m) => { cfg.enabled = m.checked; save(); refresh(); } },
      { label: 'Start with Windows', type: 'checkbox', checked: autostart(), click: (m) => { setAutostart(m.checked).then(push, push); } },
      { label: 'Hide to tray upon launch', type: 'checkbox', checked: !!cfg.hideOnLaunch, click: (m) => { cfg.hideOnLaunch = m.checked; save(); push(); } },
      { label: 'Open Media Key Funnel', click: showWindow },
      { label: 'Open diagnostics log', click: () => { if (!fs.existsSync(logPath)) log('log created'); shell.openPath(logPath); } },
      { type: 'separator' },
      { label: 'Quit', click: () => app.quit() },
    ]);
  }
  function refreshTray() {
    if (!tray) return;
    const t = active(), on = cfg.enabled && t;
    tray.setImage(nativeImage.createFromPath(asset(on ? 'tray-on.png' : 'tray-off.png')).resize({ width: 32, height: 32 }));
    tray.setToolTip(on ? `Media Key Funnel — keys go to ${t.name}` : 'Media Key Funnel — paused (keys behave normally)');
  }
  async function setAutostart(v) {
    if (!v) {
      await schtasks(['/Delete', '/TN', TASK, '/F']);                // harmless if there is none
      loginItem(false); autostartOn = false; cfg.autostartPath = ''; save(); log('autostart: off');
      return;
    }
    let r = { ok: false, out: 'not attempted' };
    const f = path.join(app.getPath('userData'), 'autostart-task.xml');
    try {
      fs.mkdirSync(path.dirname(f), { recursive: true });
      fs.writeFileSync(f, Buffer.concat([Buffer.from([0xFF, 0xFE]), Buffer.from(taskXml(), 'utf16le')]));
      r = await schtasks(['/Create', '/TN', TASK, '/XML', f, '/F']);
    } catch (e) { r = { ok: false, out: e.message }; }
    try { fs.unlinkSync(f); } catch (_) {}
    if (r.ok) { loginItem(false); log('autostart: scheduled logon task'); }
    else { loginItem(true); log(`autostart: sign-in entry (task refused: ${r.out.slice(0, 160)})`); }
    autostartOn = true; cfg.autostartPath = exePath; save();
  }

  // ---- IPC ---------------------------------------------------------------
  const prettify = (exe) => { const b = exe.replace(/\.exe$/i, ''); return NICE[b.toLowerCase()] || (b === b.toLowerCase() ? b[0].toUpperCase() + b.slice(1) : b); };
  async function makeTarget(p) {
    const exe = path.basename(p).toLowerCase();
    const id = Date.now().toString(36) + Math.random().toString(36).slice(2, 5);
    await fetchIcon(id, p);
    return { id, name: prettify(path.basename(p)), exe, path: p };
  }
  ipcMain.handle('state:get', () => { refreshRunning(); return state(); });
  ipcMain.handle('active:set', (_e, id) => activate(id));
  ipcMain.handle('enabled:set', (_e, v) => { cfg.enabled = !!v; save(); refresh(); });
  ipcMain.handle('autostart:set', async (_e, v) => { await setAutostart(v); push(); });
  ipcMain.handle('apps:list', async () => {
    let list = []; try { list = native.listApps(); } catch (_) {}
    list = list.filter((a) => !cfg.targets.some((t) => t.exe === a.exe));
    return Promise.all(list.map(async (a) => {
      let icon = ''; try { icon = (await app.getFileIcon(a.path, { size: 'large' })).toDataURL(); } catch (_) {}
      return { path: a.path, name: prettify(path.basename(a.path)), title: a.title, icon };
    }));
  });
  ipcMain.handle('apps:add', async (_e, a) => {
    if (!a || !a.path || cfg.targets.some((t) => t.exe === path.basename(a.path).toLowerCase())) return;
    const t = await makeTarget(a.path);
    cfg.targets.push(t);
    if (!cfg.activeId) cfg.activeId = t.id;
    save(); refreshRunning(); refresh();
  });
  ipcMain.handle('apps:browse', async () => {
    modalOpen = true;
    try {
      const r = await dialog.showOpenDialog(win, { title: 'Choose an app', properties: ['openFile'], filters: [{ name: 'Applications', extensions: ['exe'] }] });
      return r.canceled || !r.filePaths[0] ? null : r.filePaths[0];
    } finally { modalOpen = false; if (winAlive()) win.focus(); }
  });
  ipcMain.handle('apps:remove', (_e, id) => {
    cfg.targets = cfg.targets.filter((t) => t.id !== id);
    iconUrls.delete(id); try { fs.unlinkSync(iconFile(id)); } catch (_) {}
    if (cfg.activeId === id) cfg.activeId = cfg.targets[0] ? cfg.targets[0].id : null;
    save(); refresh();
  });
  ipcMain.handle('hotkey:record', (_e, on) => {
    if (on) { recordingHotkey = true; if (cycleAccel) { try { globalShortcut.unregister(cycleAccel); } catch (_) {} cycleAccel = null; } }
    else { recordingHotkey = false; hotkeyError = registerCycle(cfg.hotkey).ok ? '' : 'Another app already uses that shortcut.'; push(); }
  });
  async function setHotkey(accel) {
    recordingHotkey = false;
    if (typeof accel !== 'string' || accel.length > 60 || !/^[\w+\-.,\/;'\[\]\\`=]+$/.test(accel)) { registerCycle(cfg.hotkey); return { ok: false, error: 'That shortcut isn’t valid.' }; }
    const r = registerCycle(accel);
    if (r.ok) { cfg.hotkey = accel; hotkeyError = ''; save(); log(`hotkey set: ${accel}`); }
    else { hotkeyError = registerCycle(cfg.hotkey).ok ? '' : hotkeyError; }
    push();
    return r;
  }
  ipcMain.handle('hotkey:set', (_e, accel) => setHotkey(accel));
  ipcMain.handle('hotkey:reset', () => setHotkey(DEFAULT_HOTKEY));
  ipcMain.handle('overlay:set', (_e, v) => { cfg.overlay = !!v; save(); push(); });
  ipcMain.handle('sound:set', (_e, v) => { cfg.sound = !!v; save(); push(); });
  ipcMain.handle('speak:set', (_e, v) => { cfg.speak = !!v; save(); push(); });
  ipcMain.handle('hideonlaunch:set', (_e, v) => { cfg.hideOnLaunch = !!v; save(); push(); });
  ipcMain.handle('onlyrunning:set', (_e, v) => { cfg.onlyRunning = !!v; save(); push(); });
  // Fallback voice: Windows System.Speech, only used if the overlay page could not speak by itself.
  ipcMain.on('speak:fallback', (_e, text) => {
    if (typeof text !== 'string' || !text || text.length > 80) return;
    try {
      const c = spawn('powershell.exe', ['-NoProfile', '-NonInteractive', '-WindowStyle', 'Hidden', '-Command',
        'Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Speak($env:MKF_SAY)'],
        { env: { ...process.env, MKF_SAY: text }, windowsHide: true, stdio: 'ignore' });
      c.on('error', () => {}); c.unref();
      log('speak: fallback voice');
    } catch (_) {}
  });
  ipcMain.handle('open:kofi', () => shell.openExternal(KOFI_URL));
  ipcMain.handle('win:hide', () => hideToTray());
  ipcMain.handle('win:minimize', () => { if (winAlive()) { enterTaskbarMode(); win.minimize(); } });
  ipcMain.handle('key:send', (_e, id) => pressKey(id));

  // ---- lifecycle ---------------------------------------------------------
  app.on('second-instance', (_e, argv) => { if (!argv.includes('--hidden')) showWindow(); });
  app.on('window-all-closed', (e) => e.preventDefault());
  // After a display-driver reset (Win+Ctrl+Shift+B) Chromium restarts its GPU process; reload our pages so they draw again.
  app.on('child-process-gone', (_e, d) => {
    if (d.type !== 'GPU') return;
    log(`gpu process gone (${d.reason}): refreshing windows`);
    setTimeout(() => { if (winAlive()) win.webContents.reload(); if (ov && !ov.isDestroyed()) ov.destroy(); }, 800);
  });
  app.on('will-quit', () => { globalShortcut.unregisterAll(); capture.destroy(); smtc.stop(); });

  app.whenReady().then(() => {
    refreshRunning();
    syncAutostart().then(push, push);
    ensureIcons().then((n) => { if (n) push(); }, () => {});
    tray = new Tray(nativeImage.createFromPath(asset('tray-on.png')).resize({ width: 32, height: 32 }));
    tray.on('click', toggleWindow);
    tray.on('right-click', () => { refreshRunning(); tray.popUpContextMenu(buildMenu()); });
    refreshTray();
    { const r = registerCycle(cfg.hotkey); hotkeyError = r.ok ? '' : r.error; }
    applyShortcuts().then(() => log(`started v${app.getVersion()} exe=${exePath} capture=${captureMode} args=${process.argv.slice(1).join(' ') || '-'} systemUptime=${Math.round(os.uptime())}s`));
    setInterval(() => { if (winAlive() && win.isVisible()) { refreshRunning(); pushIfChanged(); } }, 3000);
    setTimeout(trim, 5000);                                      // idle memory is also trimmed whenever the window or overlay goes away
    const quiet = process.argv.includes('--hidden') || app.getLoginItemSettings().wasOpenedAtLogin;
    let dispT = null;                                              // display changes (reset, scaling, monitors): re-check size and repaint
    const onDisplay = () => {
      clearTimeout(dispT);
      dispT = setTimeout(() => {
        if (!winAlive()) return;
        if (!win.isMinimized()) {
          if (taskbarMode) { applyScale(screen.getDisplayMatching(win.getBounds()).workArea); keepOnScreen(); }
          else if (win.isVisible()) placeWindow();
        }
        fixSize(); win.webContents.invalidate();
      }, 700);
    };
    for (const ev of ['display-metrics-changed', 'display-added', 'display-removed']) screen.on(ev, onDisplay);
    if (cfg.hideOnLaunch) log('hide to tray upon launch: starting without a window');
    else launchInTaskbar(quiet);                                 // a taskbar button; a quiet start (e.g. with Windows) begins minimised, a normal one visible
  });
}
