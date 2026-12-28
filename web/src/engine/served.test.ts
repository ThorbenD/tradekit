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
