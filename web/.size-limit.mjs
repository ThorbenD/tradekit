import { readFileSync } from 'node:fs';

// Follow the app entry's static imports, including chunks renamed by the bundler.
const manifest = JSON.parse(readFileSync(new URL('./dist/.vite/manifest.json', import.meta.url), 'utf8'));
const startup = new Set();
function collect(key) {
  const { file, imports = [] } = manifest[key];
  if (startup.has(file)) return;
  startup.add(file);
  for (const dependency of imports) collect(dependency);
}
collect('index.html');

export default [
  { name: 'app js', path: [...startup].map(file => `dist/${file}`), limit: '90 kB' },
  {
    name: 'engine worker js',
    path: 'dist/assets/worker-*.js',
    limit: '33.6 kB'
  },
  {
    name: 'history worker js',
    path: 'dist/assets/fill-worker-*.js',
    limit: '9 kB'
  },
  {
    name: 'heatmap worker js',
    path: 'dist/assets/heat-worker-*.js',
    limit: '4.92 kB'
  },
  {
    name: 'heatmap wasm',
    path: 'dist/assets/heatmap-*.wasm',
    limit: '27 kB',
    gzip: true
  },
  {
    name: 'engine wasm',
    path: 'dist/assets/tradoor_wasm_bg-*.wasm',
    limit: '199.9 kB',
    gzip: true
  },
  {
    name: 'footprint wasm',
    path: 'dist/assets/footprint-*.wasm',
    limit: '13 kB',
    gzip: true
  },
  {
    name: 'rules wasm',
    path: 'dist/assets/rules-*.wasm',
    limit: '54 kB',
    gzip: true
  },
  {
    name: 'frost script wasm',
    path: 'dist/assets/frost-script-*.wasm',
    limit: '123.75 kB',
    gzip: true
  },
  {
    name: 'order signer wasm',
    path: 'dist/assets/trade-*.wasm',
    limit: '32 kB',
    gzip: true
  },
  {
    name: 'lighter signer wasm',
    path: 'dist/assets/lighter-*.wasm',
    limit: '24 kB',
    gzip: true
  },
  {
    name: 'history from exchanges js',
    path: 'dist/assets/fill-exchange-*.js',
    limit: '9 kB'
  },
  {
    name: 'spaghetti worker js',
    path: 'dist/assets/spaghetti-worker-*.js',
    limit: '14 kB'
  },
  {
    name: 'spaghetti wasm',
    path: 'dist/assets/spaghetti-*.wasm',
    limit: '20 kB',
    gzip: true
  },
  {
    name: 'order book worker js',
    path: 'dist/assets/book-worker-*.js',
    limit: '20 kB'
  },
  {
    name: 'order book wasm',
    path: 'dist/assets/book-*.wasm',
    limit: '39 kB',
    gzip: true
  },
  {
    name: 'tape wasm',
    path: 'dist/assets/tape-*.wasm',
    limit: '8.5 kB',
    gzip: true
  },
  {
    name: 'order core wasm, Binance',
    path: 'dist/assets/order-binance-*.wasm',
    limit: '160 kB',
    gzip: true
  },
  {
    name: 'order core wasm, BingX',
    path: 'dist/assets/order-bingx-*.wasm',
    limit: '160 kB',
    gzip: true
  },
  {
    name: 'order core wasm, Bitget',
    path: 'dist/assets/order-bitget-*.wasm',
    limit: '160 kB',
    gzip: true
  },
  {
    name: 'order core wasm, Bitunix',
    path: 'dist/assets/order-bitunix-*.wasm',
    limit: '160 kB',
    gzip: true
  },
  {
    name: 'order core wasm, Bybit',
    path: 'dist/assets/order-bybit-*.wasm',
    limit: '160 kB',
    gzip: true
  },
  {
    name: 'order core wasm, Gate',
    path: 'dist/assets/order-gate-*.wasm',
    limit: '160 kB',
    gzip: true
  },
  {
    name: 'order core wasm, Hyperliquid',
    path: 'dist/assets/order-hyperliquid-*.wasm',
    limit: '160 kB',
    gzip: true
  },
  {
    name: 'order core wasm, Lighter',
    path: 'dist/assets/order-lighter-*.wasm',
    limit: '160 kB',
    gzip: true
  },
  {
    name: 'order core wasm, OKX',
    path: 'dist/assets/order-okx-*.wasm',
    limit: '160 kB',
    gzip: true
  },
];
