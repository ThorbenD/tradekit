// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

// Velo comparison: tradoor's value of a pane at given bar times, from a
// tradoor server's API, beside Velo's reading when a reference file is given.
//
//   deno run --allow-net --allow-read scripts/velo-compare.ts \
//     --api http://127.0.0.1:8080 --coin BTC --tf 15m --pane oi \
//     --at 2026-12-26T08:00Z,2026-12-26T08:15Z
//   deno run --allow-net --allow-read scripts/velo-compare.ts \
//     --api http://127.0.0.1:8080 --reference .claude/docs/velo-reference/reference.csv
//
// Prints CSV: pane,coin,tf,time,tradoor,velo,diff,diff_pct. Times are bar
// opens in UTC, as Velo's crosshair shows them. Panes and the value read, each
// with Velo's defaults:
//   oi            open interest in coins, the bar's close
//   funding       percent per --hours (default 1), OI-weighted, --view close
//   premium       percent, venues alike (--agg avg|oi), --view avg (or close)
//   premium-usd   the same in dollars
//   volume        perpetuals' volume in dollars; spot-volume the four spot markets'
//   liq-long, liq-short, liq   liquidations in coins (Phase 3: per venue)
// --venues narrows Velo's eight (default all of them).

const VELO8 = 'binance-usdt,bybit-usdt,okx-usdt,deribit-usd,hyperliquid-usd,binance-usd,bybit-usd,okx-usd';
const STEPS: Record<string, number> = { '1m': 60_000, '5m': 300_000, '15m': 900_000, '30m': 1_800_000, '1h': 3_600_000, '1d': 86_400_000 };

type Pane = 'oi' | 'funding' | 'premium' | 'premium-usd' | 'volume' | 'spot-volume' | 'liq' | 'liq-long' | 'liq-short';
const SPOT4 = 'binance-spot,coinbase-spot,bybit-spot,okx-spot';

interface Options {
  hours: number;
  venues: string;
  view?: string;
  agg?: string;
}
interface Ask {
  pane: Pane;
  coin: string;
  tf: string;
  time: number;
  velo?: number;
}

function args(): Record<string, string> {
  const out: Record<string, string> = {};
  for (let i = 0; i < Deno.args.length; i += 2) out[Deno.args[i].replace(/^--/, '')] = Deno.args[i + 1];
  return out;
}

/** The pane's series for one coin and step over [from, to), as time → value. */
async function series(api: string, pane: Pane, coin: string, step: number, from: number, to: number, o: Options): Promise<Map<number, number>> {
  const q = `coin=${coin}&step=${step}&from=${from}&to=${to}`;
  const agg = o.agg ? `&agg=${o.agg}` : '';
  const url = {
    oi: `${api}/api/open-interest?${q}&venues=${o.venues}`,
    funding: `${api}/api/funding-venues?${q}&venues=${o.venues}${agg}`,
    premium: `${api}/api/premium?${q}&venues=${o.venues}${agg}`,
    'premium-usd': `${api}/api/premium?${q}&venues=${o.venues}${agg}&measure=usd`,
    volume: `${api}/api/volume?${q}&venues=${o.venues}`,
    'spot-volume': `${api}/api/volume?${q}&venues=${SPOT4}`,
    liq: `${api}/api/liquidation-history?${q}&venues=${o.venues}`,
    'liq-long': `${api}/api/liquidation-history?${q}&venues=${o.venues}`,
    'liq-short': `${api}/api/liquidation-history?${q}&venues=${o.venues}`,
  }[pane];
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: ${res.status} ${await res.text()}`);
  const v = await res.json();
  const map = new Map<number, number>();
  const col = (k: string) => v[k] as (number | null)[];
  const value = (i: number): number | null => {
    switch (pane) {
      case 'oi':
        return col('close')[i];
      case 'funding': {
        // Percent an hour, in --hours' terms; Velo's View Close by default.
        const x = (o.view === 'avg' ? col('avg') : col('close'))[i];
        return x === null ? null : x * o.hours;
      }
      case 'premium':
      case 'premium-usd':
        return (o.view === 'close' ? col('close') : col('avg'))[i];
      case 'volume':
      case 'spot-volume':
        return col('quote')[i];
      case 'liq':
        return (col('long')[i] ?? 0) + (col('short')[i] ?? 0);
      case 'liq-long':
        return col('long')[i];
      case 'liq-short':
        return col('short')[i];
    }
  };
  (v.time as number[]).forEach((t, i) => {
    const x = value(i);
    if (x !== null && x !== undefined) map.set(t, x);
  });
  return map;
}

function readReference(path: string): Ask[] {
  const lines = Deno.readTextFileSync(path).trim().split('\n').slice(1);
  return lines.filter((l) => l.trim() && !l.startsWith('#')).map((l) => {
    const [pane, coin, tf, time, velo] = l.split(',');
    return { pane: pane as Pane, coin, tf, time: Date.parse(time), velo: Number(velo) };
  });
}

async function main() {
  const a = args();
  const api = (a.api ?? 'http://127.0.0.1:8080').replace(/\/$/, '');
  const o: Options = { hours: Number(a.hours ?? 1), venues: a.venues ?? VELO8, view: a.view, agg: a.agg };
  const asks: Ask[] = a.reference
    ? readReference(a.reference)
    : (a.at ?? '').split(',').filter(Boolean).map((t) => ({ pane: (a.pane ?? 'oi') as Pane, coin: a.coin ?? 'BTC', tf: a.tf ?? '15m', time: Date.parse(t) }));
  console.log('pane,coin,tf,time,tradoor,velo,diff,diff_pct');
  // One request per pane, coin and timeframe, covering all its times.
  const groups = new Map<string, Ask[]>();
  for (const ask of asks) groups.set(`${ask.pane}|${ask.coin}|${ask.tf}`, [...(groups.get(`${ask.pane}|${ask.coin}|${ask.tf}`) ?? []), ask]);
  for (const group of groups.values()) {
    const { pane, coin, tf } = group[0];
    const step = STEPS[tf];
    if (!step) throw new Error(`timeframe ${tf}: one of ${Object.keys(STEPS).join(', ')}`);
    const times = group.map((g) => g.time);
    const got = await series(api, pane, coin, step, Math.min(...times), Math.max(...times) + step, o);
    for (const ask of group) {
      const ours = got.get(ask.time);
      const velo = ask.velo;
      const diff = ours !== undefined && velo !== undefined ? ours - velo : undefined;
      const pct = diff !== undefined && velo ? (diff / Math.abs(velo)) * 100 : undefined;
      console.log([pane, coin, tf, new Date(ask.time).toISOString(), ours ?? '', velo ?? '', diff ?? '', pct?.toFixed(3) ?? ''].join(','));
    }
  }
}

if (import.meta.main) await main();
