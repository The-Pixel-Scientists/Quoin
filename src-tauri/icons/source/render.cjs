// SPDX-License-Identifier: AGPL-3.0-or-later
// Renders the icon drawings in this folder to PNG at every size the icon
// files need, using Playwright's Chromium. Run pack.py afterwards. See README.md.
const { readFileSync, mkdirSync } = require('node:fs');
const { join } = require('node:path');
const { chromium } = require('playwright');

const here = __dirname;
const out = join(here, 'build');
mkdirSync(out, { recursive: true });

// [drawing, sizes]
const jobs = [
  ['quoin-icon-small', [16, 24, 32, 64]],
  ['quoin-icon-full', [48, 64, 128, 256, 512]],
  ['quoin-icon', [64, 128, 256, 512, 1024]],
];

(async () => {
const browser = await chromium.launch();
const page = await browser.newPage();
for (const [name, sizes] of jobs) {
  const svg = readFileSync(join(here, `${name}.svg`), 'utf8');
  const src = `data:image/svg+xml;base64,${Buffer.from(svg).toString('base64')}`;
  for (const size of sizes) {
    await page.setViewportSize({ width: size, height: size });
    await page.setContent(`<style>html,body{margin:0;background:transparent}</style><img src="${src}" width="${size}" height="${size}" style="display:block">`); // nosemgrep: javascript.playwright.security.audit.playwright-setcontent-injection.playwright-setcontent-injection (build script, src is our own icon file)
    await page.locator('img').screenshot({ path: join(out, `${name}-${size}.png`), omitBackground: true });
  }
}
await browser.close();
})();
