// Prints the CHANGELOG.md section for a version (default: the app's current version), for use as the GitHub release notes.
import fs from 'node:fs';
import path from 'node:path';
import { root, checkedVersion } from './lib.mjs';

const version = process.argv[2]?.replace(/^v/, '') || checkedVersion();
const lines = fs.readFileSync(path.join(root, 'CHANGELOG.md'), 'utf8').split(/\r?\n/);
const start = lines.findIndex((l) => l.trim() === `## ${version}`);
if (start < 0) {
  console.log(`Media Key Funnel ${version}`);
} else {
  const end = lines.findIndex((l, i) => i > start && /^## /.test(l));
  const body = lines.slice(start + 1, end < 0 ? undefined : end).join('\n').trim();
  console.log(body || `Media Key Funnel ${version}`);
}
console.log(`\n---\n**Install:** run \`MediaKeyFunnel-${version}-Setup.exe\` (no admin needed), or use \`MediaKeyFunnel-${version}-Portable.exe\` with no install. Windows 10 (1809+) and 11, x64. The files are not code-signed, so SmartScreen may warn the first time: *More info → Run anyway*.`);
