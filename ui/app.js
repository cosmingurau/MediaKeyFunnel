/* An app, not a web page: no right-click menu, no dragging of images or links, no middle-click scrolling. (The native side switches the
   browser's own menu and shortcuts off as well; this is the second line.) */
for (const ev of ['contextmenu', 'dragstart', 'dragover', 'drop', 'auxclick']) document.addEventListener(ev, (e) => e.preventDefault(), true);
document.addEventListener('mousedown', (e) => { if (e.button === 1) e.preventDefault(); }, true);

const $ = (id) => document.getElementById(id);
let S = { targets: [], activeId: null, enabled: true, autostart: false, blocked: [] };

function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }
function icon(src, name, cls) {
  if (src) { const i = el('img', cls || 'ico'); i.src = src; i.alt = ''; return i; }
  return el('div', cls || 'ico', (name || '?')[0].toUpperCase());
}

/* ---------- render ---------- */
function render() {
  const act = S.targets.find((t) => t.id === S.activeId) || null;
  const live = S.enabled && !!act;
  $('master').checked = S.enabled; $('master').disabled = !act;
  $('mtext').textContent = !act ? 'Idle' : S.enabled ? 'On' : 'Off';
  $('auto').checked = S.autostart;
  const st = $('status'); st.classList.toggle('off', !live);
  $('to').textContent = !act ? 'No app chosen yet' : S.enabled ? 'Media keys go only to' : 'Funnel paused';
  $('tname').textContent = !act ? 'Add an app to start' : S.enabled ? act.name : 'Keys work normally';
  const w = $('warn');
  if (S.blocked && S.blocked.length) { w.hidden = false; w.textContent = 'Another app already holds ' + S.blocked.join(', ') + '. Close it, then toggle the funnel.'; }
  else w.hidden = true;
  funnel.live = live ? 1 : 0;
  renderExtra();

  const list = $('list'); list.replaceChildren();
  if (!S.targets.length) {
    const e = el('div', 'empty'); e.append(el('b', null, 'Nothing here yet'), 'Add the browser, MusicBee or any player. Your media keys will control only that app.');
    list.append(e);
  }
  for (const t of S.targets) {
    const c = el('div', 'card' + (t.id === S.activeId ? ' on' : ''));
    c.tabIndex = 0; c.setAttribute('role', 'radio'); c.setAttribute('aria-checked', String(t.id === S.activeId));
    const m = el('div', 'meta'); m.append(el('div', 'n', t.name));
    const s = el('div', 's'); s.append(el('span', 'dot' + (t.running ? ' run' : '')), document.createTextNode(t.running ? 'Running' : 'Not running'));
    m.append(s);
    const rm = el('button', 'rm'); rm.title = 'Remove ' + t.name; rm.setAttribute('aria-label', 'Remove ' + t.name);
    rm.innerHTML = '<svg width="11" height="11" viewBox="0 0 12 12"><path d="M1.500 1.500l9 9m0-9l-9 9" stroke="currentColor" stroke-width="1.700" stroke-linecap="round"/></svg>';
    rm.onclick = (ev) => { ev.stopPropagation(); mkf.removeApp(t.id); };
    c.append(icon(t.icon, t.name), m, rm, el('div', 'radio'));
    const pick = () => mkf.setActive(t.id);
    c.onclick = pick; c.onkeydown = (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick(); } };
    list.append(c);
  }
}

/* ---------- add sheet ---------- */
async function openSheet() {
  const items = $('items'); items.replaceChildren(el('div', 'shim'), el('div', 'shim'), el('div', 'shim'));
  $('sheet').classList.add('open'); $('win').classList.add('modal-open');
  const apps = await mkf.listApps();
  items.replaceChildren();
  if (!apps.length) items.append(el('div', 'empty', 'Every open app is already on your list.'));
  for (const a of apps) {
    const b = el('button', 'item'); const m = el('div', 'meta');
    m.append(el('div', 'n', a.name), el('div', 't', a.title));
    b.append(icon(a.icon, a.name, 'ico'), m);
    b.onclick = async () => { await mkf.addApp(a); closeSheet(); };
    items.append(b);
  }
}
const closeSheet = () => { $('sheet').classList.remove('open'); $('win').classList.remove('modal-open'); };

/* ---------- funnel canvas ---------- */
const cv = $('cv'), cx = cv.getContext('2d');
const W = 352, H = 176, AX = W / 2, Y_TOP = 60, Y_NECK = 116, Y_BOT = 142, HW_TOP = 140, HW_NECK = 19;
const dpr = Math.min(window.devicePixelRatio || 1, 2);
cv.width = W * dpr; cv.height = H * dpr; cx.scale(dpr, dpr);
const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;
const CHIPS = [{ k: 'prev', x: AX - 135 }, { k: 'play', x: AX - 45 }, { k: 'next', x: AX + 45 }, { k: 'stop', x: AX + 135 }];
const PAL = [[62, 230, 211], [138, 123, 255], [255, 111, 174]];
const funnel = { live: 1, level: 1, flash: 0, flashBad: false, glow: [0, 0, 0, 0], hl: [0, 0, 0, 0], hover: -1, down: -1, parts: [] };
const CHIP = { y: 6, w: 46, h: 32 }, CHIP_LABEL = { prev: 'Previous track', play: 'Play / Pause', next: 'Next track', stop: 'Stop' };
const ease = (t) => t * t * (3 - 2 * t);
const hw = (y) => y < Y_TOP ? HW_TOP : y < Y_NECK ? HW_TOP + (HW_NECK - HW_TOP) * ease((y - Y_TOP) / (Y_NECK - Y_TOP)) : HW_NECK;

function spawn(i, burst) {
  const c = PAL[(Math.random() * 3) | 0];
  funnel.parts.push({ x: CHIPS[i].x + (Math.random() - .5) * 30, y: 40 + Math.random() * 4, vy: burst ? .8 + Math.random() * 1.6 : .35 + Math.random() * .5,
    vx: (Math.random() - .5) * (burst ? 1.6 : .3), r: burst ? 1.4 + Math.random() * 2 : 1 + Math.random() * 1.6, c, a: 0 });
}
function pulse(key, ok) {
  const i = Math.max(0, CHIPS.findIndex((c) => c.k === key));
  funnel.glow[i] = 1; funnel.flash = 1; funnel.flashBad = !ok;
  if (!reduce) for (let n = 0; n < 22; n++) spawn(i, true);
}
function burstAll() { if (!reduce) for (let i = 0; i < 4; i++) for (let n = 0; n < 8; n++) spawn(i, true); }

function glyph(k, x, y, col) {
  cx.fillStyle = col; cx.beginPath();
  const tri = (ax, dir) => { cx.moveTo(ax, y - 6); cx.lineTo(ax + 9 * dir, y); cx.lineTo(ax, y + 6); cx.closePath(); };
  if (k === 'play') { tri(x - 8, 1); cx.rect(x + 3, y - 6, 3, 12); cx.rect(x + 8, y - 6, 3, 12); }
  else if (k === 'next') { tri(x - 7, 1); cx.rect(x + 4, y - 6, 3, 12); }
  else if (k === 'prev') { tri(x + 7, -1); cx.rect(x - 7, y - 6, 3, 12); }
  else cx.rect(x - 5.500, y - 5.500, 11, 11);
  cx.fill();
}
const rgba = (c, a) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;

function frame() {
  funnel.level += (funnel.live - funnel.level) * .08;
  const L = funnel.level;
  cx.clearRect(0, 0, W, H);

  // funnel body
  const path = new Path2D();
  const steps = 36;
  path.moveTo(AX - HW_TOP, Y_TOP);
  for (let i = 0; i <= steps; i++) { const y = Y_TOP + (Y_NECK - Y_TOP) * i / steps; path.lineTo(AX + hw(y), y); }
  path.lineTo(AX + HW_NECK, Y_BOT); path.lineTo(AX - HW_NECK, Y_BOT);
  for (let i = steps; i >= 0; i--) { const y = Y_TOP + (Y_NECK - Y_TOP) * i / steps; path.lineTo(AX - hw(y), y); }
  path.closePath();
  const fill = cx.createLinearGradient(0, Y_TOP, 0, Y_BOT);
  fill.addColorStop(0, `rgba(${(120 + 18 * L) | 0},${(120 + 3 * L) | 0},${(150 + 105 * L) | 0},${.08 + .12 * L})`);
  fill.addColorStop(1, `rgba(${(120 + 135 * L) | 0},${(120 - 9 * L) | 0},${(150 + 24 * L) | 0},${.10 + .16 * L})`);
  cx.fillStyle = fill; cx.fill(path);
  const stroke = cx.createLinearGradient(0, Y_TOP, W, Y_BOT);
  stroke.addColorStop(0, rgba([62, 230, 211], .25 + .5 * L)); stroke.addColorStop(.55, rgba([138, 123, 255], .25 + .6 * L)); stroke.addColorStop(1, rgba([255, 111, 174], .25 + .5 * L));
  const sides = new Path2D();
  for (const sg of [1, -1]) {
    sides.moveTo(AX + sg * HW_TOP, Y_TOP);
    for (let i = 1; i <= steps; i++) { const y = Y_TOP + (Y_NECK - Y_TOP) * i / steps; sides.lineTo(AX + sg * hw(y), y); }
    sides.lineTo(AX + sg * HW_NECK, Y_BOT);
  }
  cx.lineWidth = 1.5; cx.lineCap = 'round'; cx.strokeStyle = stroke; cx.stroke(sides);
  cx.beginPath(); cx.ellipse(AX, Y_TOP, HW_TOP, 9, 0, 0, Math.PI * 2);
  cx.fillStyle = `rgba(255,255,255,${.05 + .04 * L})`; cx.fill(); cx.strokeStyle = `rgba(255,255,255,${.12 + .14 * L})`; cx.lineWidth = 1; cx.stroke();

  // outlet glow
  const fl = funnel.flash, base = .18 * L;
  const g = cx.createRadialGradient(AX, Y_BOT + 2, 0, AX, Y_BOT + 2, 30);
  const gc = funnel.flashBad ? [255, 92, 122] : [120, 200, 255];
  g.addColorStop(0, rgba(gc, Math.min(.95, base + fl * .8))); g.addColorStop(1, rgba(gc, 0));
  cx.fillStyle = g; cx.fillRect(AX - 32, Y_BOT - 28, 64, 60);
  funnel.flash *= .93;

  // chips
  for (let i = 0; i < 4; i++) {
    const c = CHIPS[i], gl = funnel.glow[i]; funnel.glow[i] *= .92;
    const hl = funnel.hl[i] += ((funnel.hover === i ? 1 : 0) - funnel.hl[i]) * .3;     // eased hover highlight
    const x = c.x - CHIP.w / 2, y = CHIP.y + (funnel.down === i ? 1 : 0), w = CHIP.w, h = CHIP.h;
    cx.save();
    if (gl > .02) { cx.shadowColor = rgba(PAL[i % 3], gl); cx.shadowBlur = 20 * gl; }
    cx.beginPath(); cx.roundRect(x, y, w, h, 11);
    cx.fillStyle = `rgba(255,255,255,${.05 + .22 * gl + .02 * L + .09 * hl})`; cx.fill();
    cx.shadowBlur = 0; cx.strokeStyle = `rgba(255,255,255,${.1 + .35 * gl + .22 * hl})`; cx.lineWidth = 1; cx.stroke();
    cx.restore();
    glyph(c.k, c.x, y + h / 2, `rgba(255,255,255,${Math.min(1, .5 + .5 * gl + .25 * hl)})`);
  }

  // particles
  if (!reduce && !document.hidden) {
    const rate = .05 + .3 * L;
    if (Math.random() < rate) spawn((Math.random() * 4) | 0, false);
  }
  const ps = funnel.parts;
  for (let i = ps.length - 1; i >= 0; i--) {
    const p = ps[i];
    p.vy = Math.min(p.vy + .018, 2.6); p.y += p.vy; p.x += p.vx;
    if (p.y > Y_TOP) { p.x += (AX - p.x) * (.02 + .05 * Math.min(1, (p.y - Y_TOP) / (Y_NECK - Y_TOP))); p.vx *= .96; }
    const lim = hw(p.y) - 4;
    if (p.y > Y_TOP - 4 && Math.abs(p.x - AX) > lim) p.x = AX + Math.sign(p.x - AX) * lim;
    p.a = Math.min(1, p.a + .12) * (p.y > Y_BOT ? Math.max(0, 1 - (p.y - Y_BOT) / 16) : 1);
    if (p.y > H || p.a <= 0 && p.y > Y_BOT) { ps.splice(i, 1); continue; }
    const col = L > .5 ? p.c : [170, 168, 195];
    cx.beginPath(); cx.arc(p.x, p.y, p.r, 0, 7);
    cx.fillStyle = rgba(col, p.a * (.35 + .6 * L)); cx.shadowColor = rgba(col, .9); cx.shadowBlur = 6 * L; cx.fill(); cx.shadowBlur = 0;
  }
  requestAnimationFrame(frame);
}

/* ---------- clickable media keys ---------- */
const hasTarget = () => S.targets.some((t) => t.id === S.activeId);
function chipAt(e) {
  const r = cv.getBoundingClientRect(), x = (e.clientX - r.left) * (W / r.width), y = (e.clientY - r.top) * (H / r.height);
  return CHIPS.findIndex((c) => Math.abs(x - c.x) <= CHIP.w / 2 && y >= CHIP.y && y <= CHIP.y + CHIP.h);
}
function setHover(i) { funnel.hover = i; cv.classList.toggle('hot', i >= 0); cv.title = i >= 0 ? CHIP_LABEL[CHIPS[i].k] : ''; }
cv.onpointermove = (e) => setHover(hasTarget() ? chipAt(e) : -1);
cv.onpointerdown = (e) => { funnel.down = hasTarget() ? chipAt(e) : -1; };
cv.onpointerup = () => { funnel.down = -1; };
cv.onpointerleave = () => { funnel.down = -1; setHover(-1); };
cv.onclick = (e) => {
  const i = hasTarget() ? chipAt(e) : -1;
  if (i < 0) return;
  funnel.glow[i] = Math.max(funnel.glow[i], .5);                // instant feedback; the real result follows from the main process
  mkf.sendKey(CHIPS[i].k);
};

/* ---------- wiring ---------- */
let lastTimer;
const subs = [];
subs.push(mkf.on('state', (s) => { S = s; render(); }));
subs.push(mkf.on('key', (k) => {
  pulse(k.key, k.ok);
  const ng = $('nglow'); ng.classList.remove('hit'); void ng.offsetWidth; ng.classList.add('hit'); setTimeout(() => ng.classList.remove('hit'), 1800);
  const l = $('last'); l.textContent = k.ok ? `${k.label} sent to ${k.target} (${k.via})` : k.msg;
  l.classList.add('show'); l.classList.toggle('bad', !k.ok);
  clearTimeout(lastTimer); lastTimer = setTimeout(() => l.classList.remove('show'), 2600);
}));
subs.push(mkf.on('shown', () => { const w = $('win'); w.classList.remove('pre', 'enter'); void w.offsetWidth; w.classList.add('enter'); burstAll(); }));
subs.push(mkf.on('hidden', () => { const w = $('win'); w.classList.remove('enter'); w.classList.add('pre'); }));
$('master').onchange = (e) => mkf.setEnabled(e.target.checked);
$('auto').onchange = (e) => mkf.setAutostart(e.target.checked);
$('close').onclick = () => mkf.hide();
$('minimize').onclick = () => mkf.minimize();
$('add').onclick = openSheet;
$('sheetClose').onclick = closeSheet;
$('sheet').onclick = (e) => { if (e.target.id === 'sheet') closeSheet(); };
$('browse').onclick = async () => { const p = await mkf.browse(); if (p) { await mkf.addApp({ path: p }); closeSheet(); } };
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || recording) return;
  if ($('sheet').classList.contains('open')) closeSheet();
  else if ($('settings').classList.contains('open')) closeSettings();
  else mkf.hide();
});


/* ---------- settings, hotkey, support ---------- */
const LABEL = { Control: 'Ctrl', Super: 'Win', PageUp: 'PgUp', PageDown: 'PgDn', Up: '↑', Down: '↓', Left: '←', Right: '→', Delete: 'Del', Insert: 'Ins', Backspace: '⌫', Return: 'Enter' };
const capsOf = (acc) => acc.split('+').map((p) => LABEL[p] || p.replace(/^num/, 'Num '));
function drawCaps(host, acc) {
  host.replaceChildren();
  capsOf(acc).forEach((c, i) => { if (i) host.append(el('span', 'plus', '+')); host.append(el('kbd', null, c)); });
}
let recording = false;
function renderExtra() {
  const v = 'v' + String(S.version || '').replace(/\.0$/, '');
  $('ver2').textContent = v;
  const u = S.update || {}, ub = $('upd');
  ub.hidden = !u.available; $('about').classList.toggle('has-update', !!u.available);
  ub.classList.toggle('busy', !!u.busy); ub.classList.toggle('failed', !!u.failed && !u.busy);
  $('updtxt').textContent = u.busy ? 'Updating…' : u.failed ? 'Retry' : 'Update';
  ub.title = u.busy ? 'Downloading the update…' : u.failed ? 'The update failed. Click to try again.' : 'New version available. Click to download and start the update.';
  const hint = $('hint'); hint.replaceChildren();
  if (S.targets.length > 1 && S.hotkey) { const h = el('span', 'hk'); drawCaps(h, S.hotkey); hint.append(h, document.createTextNode(' cycles')); }
  $('ovl').checked = S.overlay !== false; $('snd').checked = !!S.sound; $('spk').checked = !!S.speak;
  $('onlyrun').checked = S.onlyRunning !== false; $('hideon').checked = !!S.hideOnLaunch;
  const actT = S.targets.find((t) => t.id === S.activeId);
  $('adm').hidden = !(S.elevated && actT); if (actT) $('admName').textContent = actT.name;
  const reset = $('rreset'); reset.hidden = S.hotkey === S.hotkeyDefault; reset.textContent = 'Reset to ' + capsOf(S.hotkeyDefault || '').join(' + ');
  if (!recording) {
    drawCaps($('caps'), S.hotkey || S.hotkeyDefault); $('rhint').textContent = 'Change';
    const m = $('rmsg'); m.textContent = S.hotkeyError || ''; m.className = 'rmsg' + (S.hotkeyError ? ' bad' : '');
  }
}
function openSettings() { $('win').classList.add('page-open'); $('settings').classList.add('open'); $('settings').setAttribute('aria-hidden', 'false'); }
function closeSettings() { stopRec(); $('win').classList.remove('page-open'); $('settings').classList.remove('open'); $('settings').setAttribute('aria-hidden', 'true'); }

function accelFromEvent(e) {
  const mods = [];
  if (e.ctrlKey) mods.push('Control'); if (e.altKey) mods.push('Alt'); if (e.shiftKey) mods.push('Shift'); if (e.metaKey) mods.push('Super');
  const c = e.code; let k = null;
  if (/^Key[A-Z]$/.test(c)) k = c.slice(3); else if (/^Digit\d$/.test(c)) k = c.slice(5); else if (/^F\d{1,2}$/.test(c)) k = c;
  else if (/^Numpad\d$/.test(c)) k = 'num' + c.slice(6);
  else k = ({ PageUp: 'PageUp', PageDown: 'PageDown', Home: 'Home', End: 'End', Insert: 'Insert', Delete: 'Delete', ArrowUp: 'Up', ArrowDown: 'Down', ArrowLeft: 'Left', ArrowRight: 'Right',
    Space: 'Space', Backspace: 'Backspace', Tab: 'Tab', Enter: 'Enter', Minus: '-', Equal: '=', Comma: ',', Period: '.', Slash: '/', Semicolon: ';', Quote: "'", BracketLeft: '[', BracketRight: ']', Backslash: '\\', Backquote: '`' })[c] || null;
  return { mods, k };
}
async function startRec() {
  if (recording) return;
  recording = true; $('rec').classList.add('listening'); $('rhint').textContent = 'Press new keys';
  $('rmsg').textContent = 'Esc to cancel'; $('rmsg').className = 'rmsg';
  await mkf.hotkeyRecord(true);
}
async function stopRec() {
  if (!recording) return;
  recording = false; $('rec').classList.remove('listening');
  await mkf.hotkeyRecord(false); renderExtra();
}
async function commit(promise) {
  const r = await promise; recording = false; $('rec').classList.remove('listening');
  if (r && !r.ok) { S.hotkeyError = r.error; }
  renderExtra();
  if (r && !r.ok) { const m = $('rmsg'); m.textContent = r.error; m.className = 'rmsg bad'; }
}
addEventListener('keydown', (e) => {
  if (!recording) return;
  e.preventDefault(); e.stopPropagation();
  if (e.key === 'Escape') { stopRec(); return; }
  if (['Control', 'Alt', 'Shift', 'Meta', 'AltGraph'].includes(e.key)) return;
  const { mods, k } = accelFromEvent(e);
  const m = $('rmsg');
  if (!k) { m.textContent = 'That key can’t be used. Try another.'; m.className = 'rmsg bad'; return; }
  if (!mods.length && !/^F\d/.test(k)) { m.textContent = 'Hold Ctrl, Alt, Shift or Win with it.'; m.className = 'rmsg bad'; return; }
  commit(mkf.setHotkey([...mods, k].join('+')));
}, true);
$('rec').onclick = () => (recording ? stopRec() : startRec());
$('rreset').onclick = () => commit(mkf.resetHotkey());
$('gear').onclick = openSettings;
$('back').onclick = closeSettings;
$('ovl').onchange = (e) => mkf.setOverlay(e.target.checked);
$('snd').onchange = (e) => mkf.setSound(e.target.checked);
$('onlyrun').onchange = (e) => mkf.setOnlyRunning(e.target.checked);
$('hideon').onchange = (e) => mkf.setHideOnLaunch(e.target.checked);
$('spk').onchange = (e) => mkf.setSpeak(e.target.checked);
$('kofi').onclick = () => mkf.openKofi();
$('ghlink').onclick = () => mkf.openGithub();
$('upd').onclick = () => { if (!(S.update && S.update.busy)) mkf.installUpdate(); };

// the window can be dragged by its title area (the buttons keep working)
document.querySelector('header .brand').addEventListener('mousedown', (e) => { if (e.button === 0) mkf.drag(); });

const painted = () => new Promise((done) => { const t = setTimeout(done, 150); requestAnimationFrame(() => requestAnimationFrame(() => { clearTimeout(t); done(); })); });
Promise.all(subs).then(() => mkf.getState()).then((s) => { S = s; render(); frame(); return painted(); }).then(() => mkf.ready());
