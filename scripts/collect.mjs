// Gathers the two deliverables into dist/, with the version in their names, and enforces the size budget (each file under 15 MB).
import fs from 'node:fs';
import path from 'node:path';
import { root, checkedVersion } from './lib.mjs';

const LIMIT = 15 * 1024 * 1024;
const version = checkedVersion(process.env.RELEASE_TAG);

const targetRoot = path.join(root, 'src-tauri', 'target');
const releaseDirs = [path.join(targetRoot, 'release'), ...(fs.existsSync(targetRoot) ? fs.readdirSync(targetRoot).map((d) => path.join(targetRoot, d, 'release')) : [])]
  .filter((d) => fs.existsSync(path.join(d, 'bundle', 'nsis')));
if (!releaseDirs.length) { console.error('No NSIS bundle found. Run "npm run dist" first.'); process.exit(1); }
const rel = releaseDirs[0];

const nsis = path.join(rel, 'bundle', 'nsis');
const setup = fs.readdirSync(nsis).filter((f) => f.endsWith('-setup.exe') && f.includes(`_${version}_`))[0];
const exe = path.join(rel, 'Media Key Funnel.exe');          // the plain program (named by mainBinaryName): runs from anywhere, no install needed
if (!setup || !fs.existsSync(exe)) { console.error(`Build output for version ${version} is incomplete.`); process.exit(1); }

const dist = path.join(root, 'dist');
fs.rmSync(dist, { recursive: true, force: true });
fs.mkdirSync(dist, { recursive: true });
const out = [
  [path.join(nsis, setup), `MediaKeyFunnel-${version}-Setup.exe`],
  [exe, `MediaKeyFunnel-${version}-Portable.exe`],
];
let bad = false;
for (const [from, name] of out) {
  fs.copyFileSync(from, path.join(dist, name));
  const size = fs.statSync(from).size;
  const ok = size <= LIMIT;
  bad ||= !ok;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}  ${(size / 1048576).toFixed(2)} MB`);
}
if (bad) { console.error('A file is over the 15 MB budget.'); process.exit(1); }
console.log(`\nYour two files are in: ${dist}`);
