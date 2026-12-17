// Connects the page to the app (the role the Electron preload scripts played).
(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const on = (ch, cb) => listen(ch, (e) => cb(e.payload));
  window.mkf = {
    getState: () => invoke('state_get'),
    setActive: (id) => invoke('active_set', { id }),
    sendKey: (id) => invoke('key_send', { id }),
    setEnabled: (v) => invoke('enabled_set', { v }),
    setAutostart: (v) => invoke('autostart_set', { v }),
    listApps: () => invoke('apps_list'),
    addApp: (a) => invoke('apps_add', { a }),
    browse: () => invoke('apps_browse'),
    removeApp: (id) => invoke('apps_remove', { id }),
    hide: () => invoke('win_hide'),
    minimize: () => invoke('win_minimize'),
    drag: () => invoke('win_drag'),
    setHotkey: (accel) => invoke('hotkey_set', { accel }),
    resetHotkey: () => invoke('hotkey_reset'),
    hotkeyRecord: (on) => invoke('hotkey_record', { on }),
    setOverlay: (v) => invoke('overlay_set', { v }),
    setSound: (v) => invoke('sound_set', { v }),
    setSpeak: (v) => invoke('speak_set', { v }),
    setOnlyRunning: (v) => invoke('onlyrunning_set', { v }),
    setAnimSpeed: (v) => invoke('animspeed_set', { v }),
    log: (m) => invoke('page_log', { m }),
    setHideOnLaunch: (v) => invoke('hideonlaunch_set', { v }),
    openKofi: () => invoke('open_kofi'),
    openGithub: () => invoke('open_github'),
    installUpdate: () => invoke('update_install'),
    checkUpdate: () => invoke('update_check_now'),
    ready: () => invoke('page_ready'),
    on,          // returns a promise that settles once the listener is registered
  };
})();
