// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assertEquals } from 'jsr:@std/assert@1';
import { FakeTime } from 'jsr:@std/testing@1/time';
import { foldSteps, OpenInterestFeed, serve, Served, stepsOf } from './served.ts';

const Q = 900_000;
const H = 4 * Q;
const DAY = 24 * H;
const day = Date.UTC(2026, 11, 27);
const seam = day + 12 * H;
const now = day + DAY + H;

const prices = (time: number[], value = 1) => {
  const c = time.map(() => value);
  return { time, open: c, high: c, low: c, close: c, mean: c };
};

Deno.test('replay keeps only served steps that are closed at the cursor', () => {
  const time = Float64Array.of(day, day + DAY);
  const stamps = [day, day + DAY, day + DAY + H, day + 2 * DAY];
  const close = [5, 10, 100, 1_000];
  for (const kind of ['cvd', 'dvol', 'basis'] as const) {
    const body = { ...prices(stamps), close, delta: close, venues: [4, 4, 4, 5], since: day };
    const out = new Float64Array(6 * time.length).fill(NaN);
    const cursor = day + DAY + H + Q; // Halfway through a served hour.
    foldSteps(kind, stepsOf(kind, body), time, out, 0, cursor - H);
    assertEquals([...out.slice(6, 8)], [5, 10], kind);
  }
});

Deno.test('CVD keeps the first bucket when its recording starts inside the bar', () => {
  const time = Float64Array.of(day - DAY, day, day + DAY);
  const out = new Float64Array(6 * time.length).fill(NaN);
  const steps = stepsOf('cvd', { time: [day, day + DAY], since: day + Q, delta: [250, 90], venues: [4, 4] });
  foldSteps('cvd', steps, time, out, 0);
  assertEquals([...out.slice(12, 15)], [NaN, 250, 90]);
});

for (const kind of ['cvd', 'dvol', 'basis'] as const) {
  Deno.test(`${kind} updates older history in an open chart after backfill completes`, async () => {
    using time = new FakeTime(now);
    using requests = holdRequests();
    const { asked } = requests;
    const series = new Served(kind, 'BTC', () => {}, kind === 'cvd' ? ['binance-spot'] : [], kind === 'basis' ? 'front' : undefined);
    const answer = (stamps: number[], backfill: number) =>
      Response.json({ ...prices(stamps), venues: stamps.map(() => 1), delta: stamps.map(() => 1), since: day, backfill });
    try {
      series.follow(DAY, day);
      asked[0]!.reply(answer([day + DAY], 0));
      await time.tickAsync(30_000);
      assertEquals(asked[1]!.url.searchParams.get('from'), String(day + DAY));
      asked[1]!.reply(answer([day + DAY], now));
      await time.tickAsync(0);
      asked[2]?.reply(answer([day, day + DAY], now));
      await time.tickAsync(0);
      assertEquals(series.steps.time, [day, day + DAY]);
      assertEquals(asked[2]!.url.searchParams.get('from'), String(day));
      await time.tickAsync(30_000);
      assertEquals(asked[3]!.url.searchParams.get('from'), String(day + DAY));
      asked[3]!.reply(answer([day + DAY], now));
      await time.tickAsync(0);
    } finally {
      series.stop();
    }
  });
}

/** Leave HTTP headers and bodies under the test's control. */
function holdRequests() {
  const real = globalThis.fetch;
  const asked: { url: URL; reply: (r: Response) => void }[] = [];
  globalThis.fetch = ((input: string) => new Promise<Response>((reply) => {
    asked.push({ url: new URL(input, 'https://test.invalid'), reply });
  })) as typeof fetch;
  return { asked, [Symbol.dispose]: () => (globalThis.fetch = real) };
}

Deno.test('scroll-back keeps both older ranges when a second is requested before the first answers', async () => {
  using time = new FakeTime(now);
  using requests = holdRequests();
  const { asked } = requests;
  const series = new Served('premium', 'BTC', () => {}, ['binance-usdt']);
  try {
    series.follow(Q, seam);
    asked[0]!.reply(Response.json(prices([seam])));
    await time.tickAsync(0);
    series.follow(Q, seam - Q);
    series.follow(Q, seam - 2 * Q);
    const parallel = asked[2];
    parallel?.reply(Response.json(prices([seam - 2 * Q])));
    await time.tickAsync(0);
    asked[1]!.reply(Response.json(prices([seam - Q])));
    await time.tickAsync(0);
    if (!parallel) asked[2]!.reply(Response.json(prices([seam - 2 * Q])));
    await time.tickAsync(0);
    assertEquals(series.steps.time, [seam - 2 * Q, seam - Q, seam]);
  } finally {
    series.stop();
  }
});

Deno.test('an unsuccessful older range is retried before the next top-up', async () => {
  using time = new FakeTime(now);
  using requests = holdRequests();
  const { asked } = requests;
  const series = new Served('funding', 'BTC', () => {});
  try {
    series.follow(Q, seam);
    asked[0]!.reply(Response.json(prices([seam, seam + Q])));
    await time.tickAsync(0);
    series.follow(Q, seam - Q);
    asked[1]!.reply(new Response(null, { status: 503 }));
    await time.tickAsync(30_000);
    assertEquals(asked[2]!.url.searchParams.get('from'), String(seam - Q));
    asked[2]!.reply(Response.json(prices([seam - Q])));
    await time.tickAsync(0);
    assertEquals(series.steps.time, [seam - Q, seam, seam + Q]);
  } finally {
    series.stop();
  }
});

for (const name of ['served step', 'OI coin'] as const) {
  Deno.test(`a body arriving after the ${name} switches cannot replace the new data`, async () => {
    using time = new FakeTime(now);
    using requests = holdRequests();
    const { asked } = requests;
    const series = new Served('funding', 'BTC', () => {});
    let oi: number[] = [];
    const pane = new OpenInterestFeed((s) => (oi = [...s[4]]));
    const body = Promise.withResolvers<unknown>();
    const slow = new Response();
    slow.json = () => body.promise;
    try {
      if (name === 'served step') series.follow(Q, seam);
      else pane.follow('BTC', Q, seam, 3);
      asked[0]!.reply(slow);
      await time.tickAsync(0);
      if (name === 'served step') series.follow(H, seam);
      else pane.follow('ETH', Q, seam, 3);
      asked[1]!.reply(Response.json(prices([seam], 2)));
      await time.tickAsync(0);
      body.resolve(prices([seam, seam + Q]));
      await time.tickAsync(0);
      assertEquals(name === 'served step' ? series.steps.cols[3] : oi, [2]);
    } finally {
      series.stop();
      pane.stop();
    }
  });
}

Deno.test('a pending top-up is single-flight, and the next poll updates its newest step', async () => {
  using time = new FakeTime(now);
  using requests = holdRequests();
  const { asked } = requests;
  const series = new Served('funding', 'BTC', () => {});
  try {
    series.follow(Q, seam);
    asked[0]!.reply(Response.json(prices([seam])));
    await time.tickAsync(0);
    await time.tickAsync(60_000);
    assertEquals(asked.length, 2);
    asked[1]!.reply(Response.json(prices([seam, seam + Q], 2)));
    await time.tickAsync(30_000);
    assertEquals(asked[2]!.url.searchParams.get('from'), String(seam + Q));
    asked[2]!.reply(Response.json(prices([seam + Q, seam + 2 * Q], 3)));
    await time.tickAsync(0);
    assertEquals(series.steps.cols[3], [2, 3, 3]);
  } finally {
    series.stop();
  }
});

Deno.test('scrolling OI back across a venue join uses the same calibration on both sides', async () => {
  using time = new FakeTime(now);
  using requests = holdRequests();
  const { asked } = requests;
  let latest: number[] = [];
  const pane = new OpenInterestFeed((s) => (latest = [...s[4]]));
  try {
    pane.follow('BTC', H, seam, 3);
    asked[0]!.reply(Response.json(prices([seam], 150)));
    await time.tickAsync(0);
    pane.follow('BTC', H, seam - H, 3);
    // A contributes 100 throughout. B joins at seam with 50. The server
    // can estimate B before seam only when the request reads both sides.
    const bounded = asked[1]!.url.searchParams.has('to');
    asked[1]!.reply(Response.json(bounded ? prices([seam - H], 100) : prices([seam - H, seam], 150)));
    await time.tickAsync(0);
    assertEquals(latest, [150, 150]);
  } finally {
    pane.stop();
  }
});

Deno.test('a liquidation day row crossing a finer history cut is retained exactly once', async () => {
  using time = new FakeTime(now);
  using requests = holdRequests();
  const { asked } = requests;
  const series = new Served('liquidations', 'BTC', () => {});
  const replyArchive = (req: typeof asked[number]) => {
    const q = req.url.searchParams;
    // The archive uses a coarse row only if its opening and duration fit.
    const got = Number(q.get('from')) <= day && Number(q.get('to') ?? now) >= day + DAY;
    req.reply(Response.json({ since: day, time: got ? [day] : [], long: got ? [21] : [], short: got ? [3] : [] }));
  };
  try {
    series.follow(H, seam);
    replyArchive(asked[0]!);
    await time.tickAsync(0);
    series.follow(H, day);
    replyArchive(asked[1]!);
    await time.tickAsync(0);
    const bars = Float64Array.of(day, day + H);
    const out = new Float64Array(6 * bars.length);
    foldSteps('liquidations', series.steps, bars, out, 0);
    assertEquals([series.steps.time, [...out.slice(8, 10)]], [[day], [24, 0]]);
  } finally {
    series.stop();
  }
});

Deno.test('OI panes and scripts share the deepest series across folding and reopening', async () => {
  using time = new FakeTime(now);
  using requests = holdRequests();
  const { asked } = requests;
  let latest: number[] = [];
  const pane = new OpenInterestFeed(([time]) => (latest = [...time]));
  const second = new OpenInterestFeed(() => {});
  const script = serve('oi@bybit-usdt,binance-usdt', 'BTC', () => {})!;
  const bars = Float64Array.of(seam - 2 * H, seam - H, seam);
  const out = new Float64Array(6 * bars.length).fill(NaN);
  try {
    pane.follow('BTC', H, seam - H, 3);
    asked[0]!.reply(Response.json(prices([seam - H, seam], 150)));
    await time.tickAsync(0);
    script.columns(bars, out, 0);
    assertEquals(asked[1]!.url.searchParams.get('from'), String(seam - 2 * H));
    const bounded = asked[1]!.url.searchParams.has('to');
    asked[1]!.reply(Response.json(prices(bounded ? [seam - 2 * H] : [...bars], 150)));
    await time.tickAsync(0);
    assertEquals(latest, [...bars]);
    second.follow('BTC', H, seam, 3);
    pane.stop();
    second.stop();
    await time.tickAsync(30_000);
    assertEquals(asked[2]!.url.searchParams.get('from'), String(seam));
    asked[2]!.reply(Response.json(prices([seam, seam + H], 151)));
    await time.tickAsync(0);
    pane.follow('BTC', H, seam, 3);
    assertEquals(asked.length, 3, 'reopening uses the script’s live feed');
    assertEquals(latest, [...bars, seam + H]);
    script.columns(bars, out, 0);
    assertEquals([...out.slice(9, 12)], [150, 150, 151]);
  } finally {
    pane.stop();
    second.stop();
    script.stop();
  }
});
