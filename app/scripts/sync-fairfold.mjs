// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Copies the parts of Fairfold's component library that Quoin uses into
// src/fairfold/, unchanged, and records where they came from in
// src/fairfold/fairfold.json. See app/README.md, "How Fairfold's interface is
// shared", for why Quoin copies rather than depends.
//
//   node scripts/sync-fairfold.mjs /path/to/Fairfold          copy and record
//   node scripts/sync-fairfold.mjs /path/to/Fairfold --check  fail if a copy has drifted
//
// Never edit a file under src/fairfold/ by hand. Change it in Fairfold, then
// run this again. Quoin's own additions live in src/ui/ and src/quoin.css.

import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

/** Paths under Fairfold's packages/ui/, copied to the same paths under src/fairfold/. */
export const FILES = [
  'src/tokens.css',
  'src/styles.css',
  'src/cx.ts',
  'src/focus.ts',
  'src/Button.tsx',
  'src/SkipLink.tsx',
  'src/EmptyState.tsx',
  'src/dialog/Dialog.tsx',
  'src/dialog/nonce.ts',
  'src/dialog/ShortcutsDialog.tsx',
  'src/data/Tabs.tsx',
  'src/layout/Notice.tsx',
  'src/layout/Tag.tsx',
  'src/scheme/colourScheme.ts',
  'src/scheme/ColourSchemeSwitch.tsx',
  'src/fonts/atkinson-hyperlegible-next-latin.woff2',
  'src/fonts/OFL.txt',
  'src/public/scheme.js',
];

const here = dirname(new URL(import.meta.url).pathname);
const target = resolve(here, '..', 'src', 'fairfold');
const manifestPath = join(target, 'fairfold.json');

const sha256 = (path) => createHash('sha256').update(readFileSync(path)).digest('hex');
/** src/tokens.css -> tokens.css; public/scheme.js stays under public/ */
const local = (file) => (file.startsWith('src/') ? file.slice(4) : file);

const [source, flag] = process.argv.slice(2);
if (!source) {
  console.error('Give the path of a Fairfold checkout.');
  process.exit(2);
}
const ui = join(resolve(source), 'packages', 'ui');
const commit = execFileSync('git', ['-C', resolve(source), 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();

if (flag === '--check') {
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
  const drifted = manifest.files.filter((f) => !existsSync(join(target, local(f.path))) || sha256(join(target, local(f.path))) !== f.sha256);
  if (drifted.length) {
    console.error(`Edited by hand: ${drifted.map((f) => f.path).join(', ')}. Change Fairfold instead.`);
    process.exit(1);
  }
  const behind = manifest.files.filter((f) => sha256(join(ui, f.path)) !== f.sha256);
  console.log(behind.length ? `Fairfold ${commit.slice(0, 7)} has changed ${behind.map((f) => f.path).join(', ')} since ${manifest.commit.slice(0, 7)}.` : 'Copies match Fairfold.');
  process.exit(0);
}

const files = FILES.map((path) => {
  const to = join(target, local(path));
  mkdirSync(dirname(to), { recursive: true });
  copyFileSync(join(ui, path), to);
  return { path, sha256: sha256(to) };
});
writeFileSync(
  manifestPath,
  JSON.stringify({ source: 'https://github.com/The-Pixel-Scientists/Fairfold', package: 'packages/ui', commit, licence: 'AGPL-3.0-or-later; fonts/ under OFL-1.1', files }, null, 2) + '\n',
);
console.log(`Copied ${files.length} files from Fairfold ${commit.slice(0, 7)}.`);
