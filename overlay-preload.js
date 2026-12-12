const { contextBridge, ipcRenderer } = require('electron');
contextBridge.exposeInMainWorld('ovl', { on: (cb) => ipcRenderer.on('overlay', (_e, d) => cb(d)), speakFallback: (t) => ipcRenderer.send('speak:fallback', t) });
