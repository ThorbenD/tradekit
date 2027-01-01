// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assertEquals } from 'jsr:@std/assert@1';
import { foldSteps, isServed, readServed, Served, servedCoin, stepFor, stepsOf } from './served.ts';

const M = 60_000;
const H = 60 * M;
const NaN_ = Number.NaN;

/** Folded into bars at `time`: six columns, as a script is given them. */
function fold(kind: Parameters<typeof foldSteps>[0], got: Record<string, (number | null)[] | number | null>, time: number[]): number[][] {
  const t = Float64Array.from(time);
  const out = new Float64Array(6 * t.length).fill(NaN_);
  foldSteps(kind, stepsOf(kind, got), t, out, 0);
  return [0, 1, 2, 3, 4, 5].map((f) => [...out.slice(f * t.length, (f + 1) * t.length)]);
}

Deno.test('names a script gives what the server records', () => {
  assertEquals(readServed('funding'), { kind: 'funding', coin: null });
  assertEquals(readServed('liquidations-usd:ETH'), { kind: 'liquidations-usd', coin: 'ETH' });
  assertEquals(readServed('oi:1000PEPE'), { kind: 'oi', coin: '1000PEPE' });
  assertEquals(readServed('bybit-perp'), null);
  assertEquals(readServed('funding:eth'), null);
  assertEquals([readServed('longshort'), readServed('longshort-okx:XAU')], [{ kind: 'longshort', coin: null }, { kind: 'longshort-okx', coin: 'XAU' }]);
  assertEquals([servedCoin('BTC', 'BTC-USD'), servedCoin(undefined, '1000PEPEUSDT')], ['BTC', '1000PEPE']);
});

Deno.test('funding folds into candles with the bar’s average, carried over a quiet bar', () => {
  const got = { time: [0, M, 2 * M], open: [1, 2, 3], high: [1, 4, 3], low: [1, 2, 0], close: [1, 3, 2], mean: [1, 3, 2] };
  const [o, h, l, c, v] = fold('funding', got, [0, 2 * M, 4 * M]);
  assertEquals([o[0], h[0], l[0], c[0], v[0]], [1, 4, 1, 3, 2]);
  assertEquals([o[1], c[1], v[1]], [3, 2, 2]);
  assertEquals([o[2], c[2], v[2]], [2, 2, 2], 'nothing in the third: the last reading carries');
  const [, , , far] = fold('funding', got, [0, 3 * H]);
  assertEquals(far[1], NaN_, 'not past two hours');
});

Deno.test('liquidations add up, shorts as the buyers, 0 once kept and NaN before', () => {
  const got = { since: 2 * M, time: [2 * M, 3 * M], long: [1, 2], short: [4, 0], longUsd: [100, 200], shortUsd: [400, 0] };
  const [, , , close, volume, buy] = fold('liquidations', got, [0, M, 2 * M, 4 * M]);
  assertEquals(volume, [NaN_, NaN_, 7, 0]);
  assertEquals(buy, [NaN_, NaN_, 4, 0]);
  assertEquals(close, volume, 'a close, so a script reads its delta');
  assertEquals(fold('liquidations-usd', got, [2 * M])[4], [700]);
});

Deno.test('orders of a size add up as liquidations do, what was bought as the buyers', () => {
  assertEquals(readServed('trades-usd-0-10K+binance-perp+bybit-spot:ETH'), { kind: 'trades-usd-0-10K+binance-perp+bybit-spot', coin: 'ETH' });
  assertEquals(readServed('trades-100k-max'), { kind: 'trades-100k-max', coin: null });
  assertEquals(readServed('trades'), null);
  const got = { since: M, time: [M, 2 * M], shortUsd: [5, 1], longUsd: [2, 0] };
  const [, , , , volume, buy] = fold('trades-100k-max', got, [0, M, 3 * M]);
  assertEquals(volume, [NaN_, 8, 0]);
  assertEquals(buy, [NaN_, 6, 0]);
});

Deno.test('the long/short ratio averages the exchanges it has, one alone when named', () => {
  const got = { time: [0, 5 * M], binance: [60, 75], bybit: [80, null], okx: [70, 75] };
  const [o, , , c, v] = fold('longshort', got, [0, 5 * M]);
  assertEquals([v[0], c[0], v[1], c[1]], [70, 70 / 30, 75, 3]);
  assertEquals(o[1], 3);
  const [, , , one] = fold('longshort-bybit', got, [0, 5 * M]);
  assertEquals(one[0], 4);
  assertEquals(Number.isNaN(one[1]), false, 'a missing reading carries the last');
});

Deno.test('steps: days for daily bars, never under five minutes for long/short', () => {
  assertEquals([stepFor(M), stepFor(M, 'longshort'), stepFor(4 * H), stepFor(24 * H), stepFor(7 * 24 * H)], [M, 5 * M, H, 24 * H, 24 * H]);
});

Deno.test('volume names the markets it adds up', () => {
  assertEquals(readServed('volume-usd:BTC@binance-usdt,okx-usd'), { kind: 'volume-usd', coin: 'BTC', venues: ['binance-usdt', 'okx-usd'] });
  assertEquals(readServed('volume@binance-spot'), { kind: 'volume', coin: null, venues: ['binance-spot'] });
  assertEquals(readServed('volume@,bybit-usd,,okx-spot'), { kind: 'volume', coin: null, venues: ['bybit-usd', 'okx-spot'] }, 'a list built from boxes');
  assertEquals([readServed('volume-usd@Binance'), readServed('volume-usd@'), readServed('volume-usd@,'), readServed('volume'), readServed('oi@binance-usdt~avg')], [null, null, null, null, null]);
});

Deno.test('volume adds up its steps, in coins or dollars, NaN before it is kept and where none traded', () => {
  const got = { since: M, time: [M, 2 * M, 3 * M], base: [1, 2, 4], quote: [100, 200, 400], venues: [2, 2, 1] };
  assertEquals(fold('volume-usd', got, [0, M, 3 * M])[4], [NaN_, 300, 400]);
  assertEquals(fold('volume', got, [0, M, 3 * M])[4], [NaN_, 3, 4]);
  assertEquals(fold('volume', { ...got, time: [M], base: [1], quote: [1], venues: [1] }, [M, 2 * M])[4], [1, NaN_], 'a minute with no market trading is not zero');
});

Deno.test('a chart asks the server, not an exchange, for every kind it keeps', () => {
  for (const name of ['oi', 'funding:ETH', 'liquidations-usd', 'longshort-okx', 'volume-usd@,binance-usdt', 'volume:BTC@okx-spot']) assertEquals(isServed(name), true, name);
  for (const name of ['bybit-perp', 'binance-spot:ETHUSDT', 'coinbase-spot@USD']) assertEquals(isServed(name), false, name);
});

Deno.test('premium and funding per venue name the venues, and how they are put together', () => {
  assertEquals(readServed('premium:BTC@binance-usdt,okx-usd'), { kind: 'premium', coin: 'BTC', venues: ['binance-usdt', 'okx-usd'] });
  assertEquals(readServed('premium-usd@,bybit-usd~oi'), { kind: 'premium-usd', coin: null, venues: ['bybit-usd'], agg: 'oi' });
  assertEquals(readServed('funding@binance-usdt~avg'), { kind: 'funding', coin: null, venues: ['binance-usdt'], agg: 'avg' });
  assertEquals(readServed('funding'), { kind: 'funding', coin: null }, 'the old aggregated funding stays');
  assertEquals([readServed('premium'), readServed('premium@binance-usdt~max'), readServed('oi@~oi'), readServed('volume@binance-spot~oi')], [null, null, null, null]);
  assertEquals(isServed('premium-usd@,okx-usd'), true);
});

Deno.test('liquidations may name Velo venues, but are never averaged', () => {
  assertEquals(readServed('liquidations@binance-usdt,okx-usd'), { kind: 'liquidations', coin: null, venues: ['binance-usdt', 'okx-usd'] });
  assertEquals(readServed('liquidations-usd:ETH@,deribit-usd'), { kind: 'liquidations-usd', coin: 'ETH', venues: ['deribit-usd'] });
  assertEquals(readServed('liquidations'), { kind: 'liquidations', coin: null }, 'every exchange followed, as before');
  assertEquals([readServed('liquidations@binance-usdt~oi'), readServed('liquidations@')], [null, null]);
});

Deno.test('volume counts its markets as premium does: a market away for part of a bar marks it, one never listed does not', () => {
  // Deribit never lists the coin: six of seven counted at most; one away in the second minute.
  const got = { since: M, time: [M, 2 * M, 3 * M], base: [1, 2, 4], quote: [100, 200, 400], venues: [6, 5, 6] };
  const [open, high, low, close, volume] = fold('volume-usd', got, [M, 3 * M]);
  assertEquals(volume, [300, 400]);
  assertEquals([low, close], [volume, volume]);
  assertEquals(open, [5, 6], 'the fewest counted in the bar');
  assertEquals(high, [6, 6], 'those that list the coin');
});

Deno.test('premium per venue: close is the last step, volume the average, open the fewest venues counted', () => {
  const got = { since: M, time: [M, 2 * M, 3 * M], avg: [0.1, 0.3, null], close: [0.2, 0.4, 0.5], venues: [8, 7, 8] };
  const [open, high, , close, volume] = fold('premium', got, [0, M, 3 * M]);
  assertEquals(close, [NaN_, 0.4, 0.5]);
  assertEquals(volume.map((v) => Math.round(v * 1e9) / 1e9), [NaN_, 0.2, NaN_], 'a step without an average leaves the bar without one');
  assertEquals(open, [NaN_, 7, 8]);
  assertEquals(high, [NaN_, 8, 8], 'high: the venues that list the coin, the most counted in a step');
  assertEquals(fold('funding', { ...got, time: [M], avg: [1], close: [2], venues: [3] }, [M, 2 * M])[3], [2, NaN_], 'no carrying over: a quiet bar is empty');
});

Deno.test('cvd names the markets whose taker delta it adds up, and is NaN before it is kept', () => {
  assertEquals(readServed('cvd:BTC@binance-usdt,okx-spot'), { kind: 'cvd', coin: 'BTC', venues: ['binance-usdt', 'okx-spot'] });
  assertEquals([readServed('cvd'), readServed('cvd@'), readServed('cvd@binance-spot~avg')], [null, null, null]);
  assertEquals([isServed('cvd@,binance-spot'), isServed('lighter-perp'), isServed('coinbase-spot:BTC@USD')], [true, false, false]);
  const got = { since: M, time: [M, 2 * M, 3 * M], delta: [5, -2, 4], venues: [4, 4, 3] };
  const cols = fold('cvd', got, [0, M, 3 * M]);
  assertEquals(cols[4], [NaN_, 3, 4], 'a bar before the recording start is not zero; the bar’s delta summed');
  assertEquals(cols[3], [NaN_, 3, 4]);
  assertEquals(cols[0], [NaN_, 4, 3], 'open is the fewest markets counted');
});

Deno.test('cvd volume sums buy and sell dollars from the same steps without changing cvd delta', () => {
  assertEquals(readServed('cvd-volume:ETH@,binance-spot'), { kind: 'cvd-volume', coin: 'ETH', venues: ['binance-spot'] });
  const got = { since: M, time: [M, 2 * M, 3 * M], buy: [6, 1, 4], sell: [1, 3, 0], delta: [5, -2, 4], venues: [4, 4, 3] };
  assertEquals(fold('cvd-volume', got, [0, M, 3 * M])[4], [NaN_, 11, 4]);
  assertEquals(fold('cvd', got, [0, M, 3 * M])[4], [NaN_, 3, 4]);
  assertEquals(fold('cvd', got, [0, M, 3 * M])[5], [NaN_, NaN_, NaN_]);
  assertEquals(fold('cvd-volume', { ...got, sell: [null, 3, 0] }, [0, M, 3 * M])[4], [NaN_, NaN_, 4]);
});

/** The server's funding for every step asked, `to` left out up to now: the URLs asked kept in `asked`. */
function fakeServer(asked: string[]): () => void {
  const real = globalThis.fetch;
  globalThis.fetch = ((input: string | URL | Request) => {
    const href = String(input);
    asked.push(href);
    const q = new URLSearchParams(href.slice(href.indexOf('?')));
    const step = Number(q.get('step'));
    const from = Math.floor(Number(q.get('from')) / step) * step;
    const to = Number(q.get('to') ?? Date.now());
    const time: number[] = [];
    for (let t = from; t < to; t += step) time.push(t);
    const v = time.map((t) => t / step);
    return Promise.resolve(new Response(JSON.stringify({ time, open: v, high: v, low: v, close: v, mean: v })));
  }) as typeof fetch;
  return () => void (globalThis.fetch = real);
}

/** Bars of 15 minutes, `count` of them up to now. */
const bars = (count: number) => {
  const last = Math.floor(Date.now() / (15 * M)) * 15 * M;
  return Float64Array.from({ length: count }, (_, i) => last - (count - 1 - i) * 15 * M);
};
const settle = () => new Promise((r) => setTimeout(r, 0));

Deno.test('CVD delta and taker volume of the same markets share one request', async () => {
  const asked: string[] = [];
  const restore = fakeServer(asked);
  const delta = new Served('cvd', 'BTC', () => {}, ['binance-spot']);
  const total = new Served('cvd-volume', 'BTC', () => {}, ['binance-spot']);
  const time = bars(5);
  try {
    for (const feed of [total, delta]) feed.columns(time, new Float64Array(6 * time.length), 0);
    await settle();
    assertEquals(asked.length, 1);
    assertEquals(new URL(asked[0]!, 'https://example.test').pathname, '/api/cvd');
    assertEquals(delta.steps, total.steps);
  } finally {
    delta.stop();
    total.stop();
    restore();
  }
});

Deno.test('a served pane asks once while the chart’s history comes in, from as far back as it is loading', async () => {
  const asked: string[] = [];
  const restore = fakeServer(asked);
  const served = new Served('funding', 'BTC', () => {});
  try {
    const all = bars(6_000);
    const reach = all[0]!;
    // The chart's history in its chunks: a first screen, then the rest behind it.
    for (const count of [600, 2_100, 3_600, 5_100, 6_000]) {
      const t = all.slice(all.length - count);
      served.columns(t, new Float64Array(6 * t.length), 0, reach);
      await settle();
    }
    assertEquals(asked.length, 1, 'one request on load');
    assertEquals(new URLSearchParams(asked[0]!.split('?')[1]).get('from'), String(reach));
    assertEquals(served.steps.time[0], reach, 'the steps reach as far back as the history');
  } finally {
    served.stop();
    restore();
  }
});

Deno.test('scrolled back past what it holds, a served pane asks for the steps before those alone', async () => {
  const asked: string[] = [];
  const restore = fakeServer(asked);
  const served = new Served('funding', 'BTC', () => {}, ['binance-usdt']);
  try {
    const all = bars(8_000);
    const first = all.slice(2_000);
    served.columns(first, new Float64Array(6 * first.length), 0, first[0]!);
    await settle();
    served.columns(all, new Float64Array(6 * all.length), 0, first[0]!);
    await settle();
    assertEquals(asked.length, 2);
    const q = new URLSearchParams(asked[1]!.split('?')[1]);
    assertEquals([q.get('from'), q.get('to')], [String(all[0]), String(first[0])], 'the older steps, up to the first held');
    const t = served.steps.time;
    assertEquals([t.length, t[0], t[1]! - t[0]!], [8_000, all[0], 15 * M], 'put in front of those held, none twice');
    // A chart of hours starts over in hours.
    const hours = Float64Array.from({ length: 100 }, (_, i) => Math.floor(all[4_000]! / H) * H + i * H);
    served.columns(hours, new Float64Array(6 * hours.length), 0, hours[0]!);
    await settle();
    assertEquals([asked.length, new URLSearchParams(asked[2]!.split('?')[1]).get('step'), new URLSearchParams(asked[2]!.split('?')[1]).has('to')], [3, String(H), false]);
    assertEquals(served.steps.time.slice(0, 2), [hours[0], hours[1]], 'nothing of the quarter hours kept');
  } finally {
    served.stop();
    restore();
  }
});

Deno.test('premium per venue loaded by a pane folds as premium per venue', async () => {
  const real = globalThis.fetch;
  globalThis.fetch = ((input: string | URL | Request) => {
    const q = new URLSearchParams(String(input).split('?')[1]);
    const step = Number(q.get('step'));
    const time = [0, 1, 2].map((i) => Math.floor(Number(q.get('from')) / step) * step + i * step);
    return Promise.resolve(new Response(JSON.stringify({ time, venues: [2, 1, 2], close: [0.1, 0.2, 0.3], avg: [0.1, 0.2, 0.3], since: time[0] })));
  }) as typeof fetch;
  const served = new Served('premium', 'BTC', () => {}, ['binance-usdt', 'okx-usdt'], 'avg');
  try {
    const t = bars(3);
    const out = new Float64Array(6 * 3).fill(NaN_);
    served.columns(t, out, 0);
    await settle();
    served.columns(t, out, 0);
    assertEquals([...out.slice(0, 3)], [2, 1, 2], 'open is the venues counted');
    assertEquals([...out.slice(3, 6)], [2, 2, 2], 'high the venues listed');
    assertEquals([...out.slice(9, 12)], [0.1, 0.2, 0.3], 'close is the premium');
    assertEquals([...out.slice(12, 15)], [0.1, 0.2, 0.3], 'volume its average');
  } finally {
    served.stop();
    globalThis.fetch = real;
  }
});

Deno.test('DVOL exposes OHLC and leaves missing bars empty', () => {
  assertEquals(readServed('dvol:BTC'), { kind: 'dvol', coin: 'BTC' });
  assertEquals([readServed('dvol@deribit-usd'), readServed('dvol~oi')], [null, null]);
  const got = { time: [M, 2 * M], open: [50, 51], high: [53, 55], low: [48, 49], close: [51, 52] };
  assertEquals(fold('dvol', got, [M, 3 * M]).slice(0, 4), [[50, NaN_], [55, NaN_], [48, NaN_], [52, NaN_]]);
});

Deno.test('basis selects one tenor and preserves missing closes and venue counts', () => {
  assertEquals(readServed('basis:BTC~front'), { kind: 'basis', coin: 'BTC', agg: 'front' });
  assertEquals(readServed('basis~next'), { kind: 'basis', coin: null, agg: 'next' });
  assertEquals([readServed('basis@okx-usd~front'), readServed('basis~avg'), readServed('funding@okx-usd~next')], [null, null, null]);
  const got = { time: [M, 2 * M], close: [5, -2], venues: [1, 3] };
  const [open, , , close] = fold('basis', got, [M, 3 * M]);
  assertEquals([open, close], [[1, NaN_], [-2, NaN_]]);
});

Deno.test('basis provenance describes the latest sample of each chart bar', () => {
  const got = { time: [M, 2 * M, 3 * M, 4 * M], close: [5, -2, 1, 2], venues: [1, 3, 1, 1], source: [1, 0, 1, 2] };
  const [, , source, close] = fold('basis', got, [M, 3 * M, 5 * M]);
  assertEquals([source, close], [[0, 2, NaN_], [-2, 2, NaN_]]);
});

Deno.test('daily DVOL and basis each fetch their retained history once while the chart fills', async () => {
  const day = 24 * H;
  const now = Math.floor(Date.now() / day) * day;
  const requested: string[] = [];
  const fetchBefore = globalThis.fetch;
  const series = [new Served('dvol', 'BTC', () => {}), new Served('basis', 'BTC', () => {}, [], 'front')];
  globalThis.fetch = (input) => {
    requested.push(String(input));
    return Promise.resolve(Response.json({ time: [] }));
  };
  try {
    const render = (time: number[]) => {
      for (const feed of series) feed.columns(Float64Array.from(time), new Float64Array(6 * time.length), 0);
    };
    render([now - day, now]);
    render([now - 2 * day, now - day, now]);
    await new Promise((resolve) => setTimeout(resolve, 0));
    assertEquals(requested.length, 2);
  } finally {
    for (const feed of series) feed.stop();
    globalThis.fetch = fetchBefore;
  }
});

Deno.test('order book depth is the last reading by a bar’s end, and stands a bar and five minutes', () => {
  assertEquals(readServed('depth-2.5'), { kind: 'depth-2.5', coin: null });
  assertEquals(readServed('depth-1-coinbase-spot:ETH'), { kind: 'depth-1-coinbase-spot', coin: 'ETH' });
  assertEquals(readServed('depth-5+okx-spot+okx-perp')?.kind, 'depth-5+okx-spot+okx-perp');
  const got = { time: [0, M, 2 * M], open: [3, 3, 2], close: [0.2, 0.5, -0.4], volume: [100, 100, 100], buy: [60, 75, 30] };
  const [n, , , c, v, b] = fold('depth-1', got, [0, 2 * M, 4 * M, 10 * M]);
  assertEquals([n[0], c[0], v[0], b[0]], [3, 0.5, 100, 75]);
  assertEquals([n[1], c[1], c[2]], [2, -0.4, -0.4], 'the next bar opens with it');
  assertEquals(c[3], NaN_, 'not past a bar and five minutes');
});
