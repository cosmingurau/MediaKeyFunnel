// Owns the media-key capture. Preferred: hook on its own thread. Fallback: hook on the main thread.
// If the worker is slow to start (e.g. right after sign-in) the main-thread hook takes over at once so no key leaks,
// and the worker is retried in the background (with growing delays) and swapped in as soon as it is ready.
const { Worker } = require('worker_threads');
const path = require('path');
const native = require('./native');

const WORKER_LABEL = 'keyboard hook (own thread)';
const MAIN_LABEL = 'keyboard hook (main thread)';
const RETRY_DELAYS = [5000, 15000, 30000, 60000];

class Capture {
  constructor(onKey, log) {
    this.onKey = onKey; this.log = log;
    this.onLost = null;      // the worker died while armed: caller should re-arm
    this.onUpgrade = null;   // fallback hook replaced by the worker hook: (label) => void
    this.w = null; this.ready = false; this.mode = 'off';   // 'off' | 'worker' | 'main'
    this.wantArmed = false;
    this._readyP = Promise.resolve(false); this._armRes = null; this._retryT = null; this._retryN = 0;
  }
  get armed() { return this.mode !== 'off'; }

  _beginSpawn() {
    if (this.w) return this._readyP;
    let w;
    try {
      const file = path.join(__dirname, 'hookworker.js').replace('app.asar' + path.sep, 'app.asar.unpacked' + path.sep);
      w = new Worker(file);
    } catch (e) { this.log('hook worker failed to start: ' + e.message); this._readyP = Promise.resolve(false); return this._readyP; }
    this.w = w; this.ready = false;
    this._readyP = new Promise((resolve) => {
      const timer = setTimeout(() => {
        if (this.w === w && !this.ready) { this.log('hook worker did not start in time; will retry'); this._kill(); resolve(false); }
      }, 20000);
      w.on('message', (m) => {
        if (m.ready) { if (this.w === w) this.ready = true; clearTimeout(timer); resolve(this.w === w); }
        else if (m.key) this.onKey(m.key, !!m.injected);
        else if (m.armed !== undefined && this._armRes) this._armRes(m.armed);
      });
      w.on('error', (e) => { this.log('hook worker error: ' + e.message); clearTimeout(timer); this._dead(w); resolve(false); });
      w.on('exit', () => { clearTimeout(timer); this._dead(w); resolve(false); });
    });
    return this._readyP;
  }
  _dead(w) {
    if (this.w !== w) return;
    const wasOnWorker = this.mode === 'worker';
    this.w = null; this.ready = false;
    if (wasOnWorker) { this.mode = 'off'; if (this.onLost) this.onLost(); }
  }
  _armWorker() {
    return new Promise((resolve) => {
      let done = false;
      const fin = (v) => { if (done) return; done = true; clearTimeout(t); if (this._armRes === fin) this._armRes = null; resolve(!!v); };
      const t = setTimeout(() => fin(false), 2000);
      this._armRes = fin;
      try { this.w.postMessage({ type: 'arm' }); } catch (_) { fin(false); }
    });
  }
  _clearRetry() { if (this._retryT) { clearTimeout(this._retryT); this._retryT = null; } }
  _scheduleRetry() {
    if (this._retryT || !this.wantArmed || this.mode === 'worker') return;
    const d = RETRY_DELAYS[Math.min(this._retryN++, RETRY_DELAYS.length - 1)];
    this._retryT = setTimeout(() => { this._retryT = null; this._tryUpgrade(); }, d);
  }
  // On the main-thread fallback: wait for (or start) the worker and move over to it.
  async _tryUpgrade() {
    if (!this.wantArmed || this.mode !== 'main') return;
    const ok = await this._beginSpawn();
    if (!this.wantArmed || this.mode !== 'main') return;
    if (ok && this.w && this.ready && await this._armWorker()) {
      if (!this.wantArmed) return;
      this._clearRetry(); this._retryN = 0;
      try { native.stopCapture(); } catch (_) {}
      this.mode = 'worker';
      this.log('hook worker ready: moved capture off the main thread');
      if (this.onUpgrade) this.onUpgrade(WORKER_LABEL);
    } else this._scheduleRetry();
  }

  async start() {
    this.wantArmed = true;
    if (this.mode === 'worker' && this.w && this.ready) return WORKER_LABEL;   // already armed
    const readyP = this._beginSpawn();
    if (!this.ready) await Promise.race([readyP, new Promise((r) => setTimeout(() => r(false), 2500))]);
    if (!this.wantArmed) return null;
    if (this.w && this.ready && await this._armWorker()) {
      if (!this.wantArmed) { try { this.w.postMessage({ type: 'disarm' }); } catch (_) {} return null; }
      this._clearRetry(); this._retryN = 0;
      try { native.stopCapture(); } catch (_) {}
      this.mode = 'worker';
      return WORKER_LABEL;
    }
    try {
      if (native.startCapture((id) => this.onKey(id, false))) {
        this.mode = 'main';
        if (this.w) this._tryUpgrade(); else this._scheduleRetry();
        return MAIN_LABEL;
      }
    } catch (e) { this.log('hook error: ' + e.message); }
    return null;
  }
  stop() {
    this.wantArmed = false; this._clearRetry(); this._retryN = 0;
    if (this.w && this.ready) { try { this.w.postMessage({ type: 'disarm' }); } catch (_) {} }
    try { native.stopCapture(); } catch (_) {}
    this.mode = 'off';
  }
  _kill() { const w = this.w; this.w = null; this.ready = false; if (w) { try { w.terminate(); } catch (_) {} } }
  destroy() { this.wantArmed = false; this._clearRetry(); this.mode = 'off'; this._kill(); try { native.stopCapture(); } catch (_) {} }
}
module.exports = Capture;
