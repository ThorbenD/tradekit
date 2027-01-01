// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { defineConfig } from 'vite';
import solid from 'vite-plugin-solid';
import { compress } from './compress.ts';
import { hoverOnly } from './hover-only.ts';
import { loadedAlready } from './loaded-already.ts';
import { preload } from './preload.ts';
import { releaseVersionDefines } from './release-version.ts';
import { scriptVersions } from './script-versions.ts';
import { LEARN, site } from './site.ts';
import { themesFile } from './theme-list.ts';

declare const process: { env: Record<string, string | undefined> };

/** Where `tradoor-server` listens in development. The page asks for /api and
 *  /data on its own origin, exactly as it will behind nginx in production. */
const server = process.env.TRADOOR_API ?? 'http://127.0.0.1:8080';

export default defineConfig({
  plugins: [solid(), site(), themesFile(), loadedAlready(), preload(), scriptVersions(), compress(), releaseVersionDefines()],
  // Typed by hand in hover-only.ts (postcss is Vite's, not ours): the same plugin shape PostCSS takes.
  css: { postcss: { plugins: [hoverOnly() as never] } },
  server: {
    port: 5173,
    // ws: the exchange stream relay for networks that block the exchanges.
    proxy: { '/api': { target: server, ws: true }, '/data': server, '/share/': server },
    // The built-in indicators' formulas live with the formula crate, and its tests read them too.
    fs: { allow: ['.', '../crates/frost-script/sources'] },
  },
  worker: {
    format: 'es',
    // Keep each worker's lazy imports inlined by default. A chunk split off the worker imports
    // back from the worker's own file, and Safari runs that file a second time
    // in the same worker on the first such import: the copy takes over the
    // messages with no charts, while the first keeps drawing what it had — on
    // an iPhone, a chart that stopped answering after a Bitget market.
    rolldownOptions: { output: { codeSplitting: false } },
    // The POC feed has no runtime imports from the chart worker, so it can load on demand.
    plugins: () => {
      let chart = false;
      return [{
        name: 'chart-poc-chunk',
        options(options) {
          chart = typeof options.input === 'string' && options.input.endsWith('/engine/worker.ts');
        },
        outputOptions(options) {
          if (!chart) return;
          return { ...options, codeSplitting: { groups: [
            { name: 'origin-poc', test: /\/engine\/origin-poc\.ts$/, priority: 1 },
            { name: 'worker-core', test: /./ },
          ] } };
        },
      }];
    },
  },
  build: {
    target: 'es2022',
    manifest: true,
    modulePreload: { polyfill: false },
    assetsInlineLimit: 0,
    // The app, the Community's showcase (a page of its own that draws scripts with the same engine),
    // the docs, and the learn pages: plain HTML for search engines.
    rolldownOptions: { input: { index: 'index.html', community: 'community.html', doc: 'doc.html', ...Object.fromEntries(LEARN.map((page) => [`learn-${page}`, `learn/${page}/index.html`])) } },
  },
});
