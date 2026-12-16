// Usage: npm run bump 1.2.3   - sets the version everywhere it is written (the CHANGELOG entry is still yours to write).
import fs from 'node:fs';
import path from 'node:path';
import { root } from './lib.mjs';

const v = process.argv[2];
if (!v || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(v)) { console.error('Usage: npm run bump <major.minor.patch>   e.g. npm run bump 1.0.0'); process.exit(1); }
const edit = (file, fn) => { const p = path.join(root, file); const a = fs.readFileSync(p, 'utf8'); const b = fn(a); if (a !== b) fs.writeFileSync(p, b); console.log(`${a === b ? 'same' : 'set '} ${file}`); };

edit('package.json', (s) => s.replace(/("version":\s*")[^"]+/, `$1${v}`));
edit('src-tauri/tauri.conf.json', (s) => s.replace(/("version":\s*")[^"]+/, `$1${v}`));
edit('src-tauri/Cargo.toml', (s) => s.replace(/^(version\s*=\s*")[^"]+/m, `$1${v}`));
edit('package-lock.json', (s) => { const j = JSON.parse(s); j.version = v; if (j.packages?.['']) j.packages[''].version = v; return JSON.stringify(j, null, 2) + '\n'; });
edit('src-tauri/Cargo.lock', (s) => s.replace(/(name = "media-key-funnel"\nversion = ")[^"]+/, `$1${v}`));
edit('README.md', (s) => s.replace(/(badge\/version-)[^-]+(-8a7bff)/, `$1${v}$2`));
console.log(`\nNext: add a "## ${v}" section to CHANGELOG.md, commit, then:  git tag v${v} && git push --tags`);
