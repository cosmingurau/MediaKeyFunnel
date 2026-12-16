// Shared helpers for the release scripts.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (p) => fs.readFileSync(path.join(root, p), 'utf8');

/** The version as written in each place that carries one. */
export function versions() {
  return {
    'package.json': JSON.parse(read('package.json')).version,
    'src-tauri/tauri.conf.json': JSON.parse(read('src-tauri/tauri.conf.json')).version,
    'src-tauri/Cargo.toml': /^version\s*=\s*"([^"]+)"/m.exec(read('src-tauri/Cargo.toml'))?.[1],
  };
}

/** Returns the single version, or exits with an error if the files disagree (or disagree with a given tag like "v1.2.3"). */
export function checkedVersion(tag) {
  const v = versions();
  const set = new Set(Object.values(v));
  if (set.size !== 1 || set.has(undefined)) {
    console.error('Version mismatch:\n' + Object.entries(v).map(([f, x]) => `  ${f}: ${x}`).join('\n') + '\nRun "npm run bump <version>" to fix.');
    process.exit(1);
  }
  const version = [...set][0];
  if (tag && tag.replace(/^v/, '') !== version) {
    console.error(`The tag "${tag}" does not match the app version ${version}. Bump the version (npm run bump ${tag.replace(/^v/, '')}), commit, and tag again.`);
    process.exit(1);
  }
  return version;
}
