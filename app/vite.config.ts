// SPDX-License-Identifier: AGPL-3.0-or-later

/// <reference types="vitest/config" />
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import type { Plugin } from 'vite';

/**
 * The maths editor's fonts (KaTeX's, MIT) served from /mathlive/fonts in
 * development and copied there in a build, since MathLive asks for a
 * folder rather than single files (issue #20).
 */
function mathliveFonts(): Plugin {
  const folder = fileURLToPath(new URL('./node_modules/mathlive/fonts/', import.meta.url));
  const files = () => readdirSync(folder).filter((f) => f.endsWith('.woff2'));
  return {
    name: 'quoin-mathlive-fonts',
    configureServer(server) {
      server.middlewares.use('/mathlive/fonts', (req, res, next) => {
        const name = (req.url ?? '').replace(/^\//, '').split('?')[0]!;
        if (!files().includes(name)) return next();
        res.setHeader('Content-Type', 'font/woff2');
        res.end(readFileSync(folder + name));
      });
    },
    generateBundle() {
      for (const name of files()) this.emitFile({ type: 'asset', fileName: `mathlive/fonts/${name}`, source: readFileSync(folder + name) });
    },
  };
}

// The Tauri shell loads http://localhost:5174 in development and app/dist in a
// release (src-tauri/tauri.conf.json), so the port is fixed.
export default defineConfig({
  plugins: [react(), tailwindcss(), mathliveFonts()],
  // public/scheme.js comes from Fairfold with the rest of src/fairfold/.
  publicDir: 'src/fairfold/public',
  clearScreen: false,
  // The guide's pages are read from docs/guide, beside this folder.
  server: { port: 5174, strictPort: true, fs: { allow: [fileURLToPath(new URL('..', import.meta.url))] } },
  // A desktop app loads from disk, so one larger chunk costs nothing on a network.
  build: { target: 'es2023', outDir: 'dist', emptyOutDir: true, chunkSizeWarningLimit: 1200 },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.{ts,tsx}'],
    setupFiles: ['src/test/setup.ts'],
  },
});
