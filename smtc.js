// Controls a specific app's Windows media session (SMTC) through a persistent Windows PowerShell worker.
// This is the channel browsers, Spotify and most modern players use on Windows 10/11.
const { spawn } = require('child_process');
const fs = require('fs');
const path = require('path');

const SCRIPT = `
$ProgressPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
try {
  Add-Type -AssemblyName System.Runtime.WindowsRuntime
  $asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation\`1' })[0]
  function Await($op, $type) { $t = $asTaskGeneric.MakeGenericMethod($type).Invoke($null, @($op)); $null = $t.Wait(4000); $t.Result }
  $null = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
  $mgrType = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]
  $mgr = Await ($mgrType::RequestAsync()) $mgrType
  [Console]::Out.WriteLine('{"ready":true}')
} catch {
  $m = ($_.Exception.Message -replace '["\\\\\\r\\n]', ' ')
  [Console]::Out.WriteLine('{"ready":false,"error":"' + $m + '"}')
  exit 1
}
[Console]::Out.Flush()
while ($true) {
  $line = [Console]::In.ReadLine()
  if ($null -eq $line) { break }
  $p = $line.Split('|')
  $toks = @()
  if ($p.Length -gt 2 -and $p[2]) { $toks = $p[2].ToLower().Split(',') }
  $res = @{ id = $p[0]; ok = $false; via = ''; sessions = @() }
  try {
    $sessions = @($mgr.GetSessions())
    $res.sessions = @($sessions | ForEach-Object { $_.SourceAppUserModelId })
    foreach ($s in $sessions) {
      $aid = $s.SourceAppUserModelId.ToLower()
      $hit = $false
      foreach ($t in $toks) { if ($t -and $aid.Contains($t)) { $hit = $true; break } }
      if (-not $hit) { continue }
      $op = $null
      switch ($p[1]) {
        'play' { $op = $s.TryTogglePlayPauseAsync() }
        'next' { $op = $s.TrySkipNextAsync() }
        'prev' { $op = $s.TrySkipPreviousAsync() }
        'stop' { $op = $s.TryStopAsync() }
      }
      if ($op) { $res.ok = [bool](Await $op ([bool])); $res.via = $s.SourceAppUserModelId }
      break
    }
  } catch { $res.err = $_.Exception.Message }
  [Console]::Out.WriteLine(($res | ConvertTo-Json -Compress -Depth 3))
  [Console]::Out.Flush()
}
`;

class Smtc {
  constructor(dir) {
    this.dir = dir; this.file = path.join(dir, 'smtc-worker.ps1');
    this.proc = null; this.ready = false; this.readyP = Promise.resolve(false);
    this.pending = new Map(); this.seq = 0; this.buf = ''; this.error = '';
  }
  start() {
    if (this.proc) return this.readyP;
    try { fs.mkdirSync(this.dir, { recursive: true }); fs.writeFileSync(this.file, SCRIPT, 'utf8'); } catch (_) {}
    let done; this.readyP = new Promise((r) => { done = r; });
    this._done = done; this.ready = false; this.buf = '';
    let p;
    try {
      p = spawn('powershell.exe', ['-NoLogo', '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', this.file],
        { windowsHide: true, stdio: ['pipe', 'pipe', 'pipe'] });
    } catch (e) { this.error = String(e.message || e); done(false); return this.readyP; }
    this.proc = p;
    p.stdout.setEncoding('utf8');
    p.stdout.on('data', (d) => this._data(d));
    p.stderr.on('data', () => {});
    p.on('error', (e) => { this.error = String(e.message || e); this._dead(p); });
    p.on('exit', () => this._dead(p));
    return this.readyP;
  }
  _data(d) {
    this.buf += d;
    let i;
    while ((i = this.buf.indexOf('\n')) >= 0) {
      const line = this.buf.slice(0, i).trim(); this.buf = this.buf.slice(i + 1);
      if (line[0] !== '{') continue;
      let m; try { m = JSON.parse(line); } catch (_) { continue; }
      if (m.ready !== undefined) { this.ready = !!m.ready; if (m.error) this.error = m.error; this._done(this.ready); }
      else if (this.pending.has(m.id)) { this.pending.get(m.id)(m); this.pending.delete(m.id); }
    }
  }
  _dead(p) {
    if (p && this.proc !== p) return;
    this.proc = null; this.ready = false; if (this._done) this._done(false);
    for (const r of this.pending.values()) r({ ok: false, dead: true });
    this.pending.clear();
  }
  async send(cmd, tokens) {
    if (!this.proc) this.start();
    const ready = await Promise.race([this.readyP, new Promise((r) => setTimeout(() => r(false), 2500))]);
    if (!ready || !this.proc) return { ok: false, unavailable: true, error: this.error };
    const id = String(++this.seq);
    const reply = new Promise((r) => { this.pending.set(id, r); setTimeout(() => { if (this.pending.delete(id)) r({ ok: false, timeout: true }); }, 3500); });
    try { this.proc.stdin.write(`${id}|${cmd}|${tokens.join(',')}\n`); } catch (_) { return { ok: false }; }
    return reply;
  }
  stop() { const p = this.proc; this.proc = null; this.ready = false; this.pending.clear(); try { if (p) p.kill(); } catch (_) {} }
}
module.exports = Smtc;
