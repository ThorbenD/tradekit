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
];
