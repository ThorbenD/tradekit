// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * What the tradoor server records, read by a Frost Script as it reads another
 * market: `close("oi")`, `close("funding:ETH")`, `volume("liquidations-usd")`.
 * Each is fetched in steps of up to an hour, topped up every half minute, and
 * folded here into the chart's bars, six columns as a market's are:
 *
 * - `oi`: open interest summed over its venues, in coins, as candles.
 * - `funding`: the funding rate weighted by open interest, percent per eight
 *   hours, as candles; its volume is the bar's average.
 * - `liquidations`, `liquidations-usd`: positions closed out on every exchange,
 *   in coins or dollars: the volume all of them, the buyers the shorts (each a
 *   forced buy), so `delta` is shorts less longs; open to close are the volume
 *   too. A bar after the server began keeping them with none is 0.
 * - `longshort`, `longshort-binance|bybit|okx`: accounts long over accounts
 *   short, on the three exchanges averaged or on one, as candles; its volume is
 *   the percentage long, the bar's average.
 * - `volume`, `volume-usd`, with the markets after an `@` (`volume-usd:BTC@binance-usdt,okx-usd`,
 *   ids as bins/server/src/volume.rs names them): the coins or dollars traded on
 *   them, summed: the volume, low and close. A bar after the server began keeping
 *   them where none of them traded is NaN, not 0. Open and high count markets as
 *   premium's do.
 * - `premium`, `premium-usd`, and `funding` with venues after an `@`, ids as
 *   open interest names them, and `~avg` or `~oi` for how they are put
 *   together (equal or by open interest; premium defaults to equal, funding to
 *   open interest): the premium of mark over index in percent or dollars, or
 *   the funding rate in percent per hour. Close and low are the step's last
 *   minute, volume the average of its minutes. Open is the fewest venues counted
 *   in a minute of the bar, high the most counted in any step loaded: the venues
 *   that list the coin, so a script dims a bar with open below high (one of them
 *   missing) and not one where a venue never had the coin. A bar without a
 *   figure is NaN: nothing is carried over.
 *
 * - `cvd`, with the markets after an `@` (ids as bins/server/src/cvd.rs names them):
 *   the takers' buys less sells in dollars on them, summed: the volume, low and
 *   close, the bar's delta (a script adds them up). Open and high count markets as
 *   volume's do; a bar before the server began keeping it, or where none of them
 *   traded, is NaN.
 * - `cvd-volume`: taker buys plus sells from the same CVD rows, in dollars.
 * - `dvol`: Deribit volatility index OHLC; a missing candle stays empty.
 * - `basis~front|next`: quarterly futures basis in percent per year. Close
 *   is the last sample. Low identifies its source: 0 live USD-OI blend,
 *   1 Binance futures-close proxy, 2 OKX mark/index close.
 * - `trades-100k-max`, `trades-usd-0-10k`: what market orders of that size, in
 *   dollars, traded: its volume all of it, in coins or dollars, the buyers what was
 *   bought. On every exchange kept, or those named after it, as depth's are.
 *
 * Bars a day or longer are read in days, which reach back as far as the
 * server keeps.
 */
import { coinOf, OI_ALL, OI_VENUES } from './open-interest';

export type ServedKind = 'oi' | 'funding' | 'liquidations' | 'liquidations-usd' | 'longshort' | 'longshort-binance' | 'longshort-bybit' | 'longshort-okx' | 'volume' | 'volume-usd' | 'premium' | 'premium-usd' | 'cvd' | 'cvd-volume' | 'dvol' | 'basis' | `trades-${string}` | `depth-${string}`;
type Aggregation = 'avg' | 'oi' | 'front' | 'next';

const NAME = /^(oi|funding|(?:liquidations|volume|premium)(?:-usd)?|longshort(?:-(?:binance|bybit|okx))?|cvd(?:-volume)?|dvol|basis|trades-[a-zA-Z0-9.+-]+|depth-[a-z0-9.+-]+)(?::([A-Z0-9]+))?(?:@([a-z,-]+))?(?:~(avg|oi|front|next))?$/;
const MARKET_ID = /^[a-z]+-[a-z]+$/;
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const REFRESH_MS = 30_000;
/** How far back to ask (the server keeps closed days for good), and the most steps it answers with. */
const KEPT_MS = 20 * 365 * DAY;
const MAX_STEPS = 19_000;
/** Open interest and funding carry their last reading this long over a bar with none. */
const CARRY_MS = 2 * HOUR;

/** A script's name for something the server records, and the coin named after it, if any. */
export function readServed(name: string): { kind: ServedKind; coin: string | null; venues?: string[]; agg?: Aggregation } | null {
  const m = NAME.exec(name);
  if (!m) return null;
  const kind = m[1] as ServedKind;
  const agg = m[4] as Aggregation | undefined;
  const tenor = agg === 'front' || agg === 'next';
  const read = { kind, coin: m[2] ?? null };
  if (kind === 'basis') return !m[3] && tenor ? { ...read, agg } : null;
  // Volume and premium are put together over the venues named.
  const must = /^(vo|cv|pr)/.test(kind);
  if (!m[3]) return !must && !agg ? read : null;
  // Funding and liquidations may name them; only premium and funding are put together otherwise than summed.
  if (!must && !/^(fu|oi|liq)/.test(kind)) return null;
  if (tenor || (agg && !/^(pr|fu)/.test(kind))) return null;
  // A script builds the list from its boxes, so an empty entry is left out.
  const venues = m[3].split(',').filter(Boolean);
  if (!venues.length || !venues.every((v) => MARKET_ID.test(v))) return null;
  return agg ? { ...read, venues, agg } : { ...read, venues };
}

/** Whether a script's name is one the server keeps, rather than an exchange's market. */
export const isServed = (name: string): boolean => NAME.test(name);

/** Volume's steps, and CVD's: the same, summed. */
const isVolume = (kind: ServedKind) => /^(vo|cv)/.test(kind);

/** Steps as long as a bar up to an hour, days for bars of a day or more; the long/short ratio is kept in fives. */
export function stepFor(barMs: number, kind?: ServedKind): number {
  const shortest = kind?.startsWith('longshort') ? 5 * MINUTE : MINUTE;
  if (barMs >= DAY) return DAY;
  for (const step of [MINUTE, 5 * MINUTE, 15 * MINUTE, 30 * MINUTE]) if (barMs <= step) return Math.max(step, shortest);
  return HOUR;
}

/** Kinds that are a bar's sums, bought and sold: nothing carries over a bar with none. */
const summed = (kind: ServedKind) => /^(liq|tr)/.test(kind);
/** Kinds whose volume is the bar's average rather than its sum. */
const averaged = (kind: ServedKind) => kind === 'funding' || kind.startsWith('longshort');

/** The server's answer as six columns a step: open, high, low, close, volume, buyers. */
interface Steps {
  time: number[];
  cols: number[][];
  since: number;
  /** Its first column is the venue count. */
  counted?: true;
}

/** One answer as columns. */
export function stepsOf(kind: ServedKind, got: Record<string, (number | null)[] | number | null>): Steps {
  const time = got.time as number[];
  const col = (k: string) => (got[k] as number[] | undefined) ?? time.map(() => Number.NaN);
  const none = time.map(() => Number.NaN);
  if (summed(kind)) {
    const [long, short] = kind === 'liquidations' ? [col('long'), col('short')] : [col('longUsd'), col('shortUsd')];
    return { time, cols: [none, none, none, none, long.map((l, i) => l + short[i]!), short], since: (got.since as number | null) ?? Infinity };
  }
  if ('avg' in got || kind === 'basis') {
    const close = col('close').map((v) => v ?? NaN);
    return { time, cols: [col('venues'), none, col('source'), close, col('avg').map((v) => v ?? NaN), none], since: (got.since as number | null) ?? Infinity, counted: true };
  }
  if (isVolume(kind)) {
    const cvd = kind === 'cvd' || kind === 'cvd-volume';
    const v = col(cvd ? 'delta' : kind === 'volume' ? 'base' : 'quote');
    const sell = col('sell');
    const total = cvd ? col('buy').map((buy, i) => (buy ?? NaN) + (sell[i] ?? NaN)) : none;
    return { time, cols: [col('venues'), none, none, none, v, total], since: (got.since as number | null) ?? Infinity, counted: true };
  }
  if (kind.startsWith('longshort')) {
    const one = kind.split('-')[1];
    const exchanges = one ? [one] : ['binance', 'bybit', 'okx'];
    const long = time.map((_, i) => {
      const read = exchanges.map((e) => (got[e] as (number | null)[] | undefined)?.[i]).filter((v): v is number => typeof v === 'number');
      return read.length ? read.reduce((a, b) => a + b, 0) / read.length : NaN;
    });
    const ratio = long.map((l) => (l < 100 ? l / (100 - l) : NaN));
    return { time, cols: [ratio, ratio, ratio, ratio, long, none], since: -Infinity };
  }
  return { time, cols: [col('open'), col('high'), col('low'), col('close'), col(kind === 'funding' ? 'mean' : 'volume'), col('buy')], since: -Infinity };
}

/** `newer` in place of `older` from its first step on, read as `newer` is (per venue, counted). */
function merge(older: Steps, newer: Steps): Steps {
  const since = Math.min(older.since, newer.since);
  if (!newer.time.length) return { ...older, since };
  const keep = older.time.findLastIndex((t) => t < newer.time[0]!) + 1;
  return { ...newer, time: older.time.slice(0, keep).concat(newer.time), cols: newer.cols.map((c, f) => older.cols[f]!.slice(0, keep).concat(c)), since };
}

/**
 * The steps folded into bars opening at `time` (each running to the next),
 * written into `out` at `at`, a column of `n` after another.
 */
export function foldSteps(kind: ServedKind, steps: Steps, time: Float64Array, out: Float64Array, at: number, lastOpen = Infinity): void {
  const n = time.length;
  const sums = summed(kind);
  const mean = averaged(kind);
  const totals = isVolume(kind);
  const { time: stamps, cols, counted, since } = steps;
  // An aggregate that crosses the replay cursor already includes later observations.
  const rows = stamps.findLastIndex((t) => t <= lastOpen) + 1;
  // The venues that list the coin: the most counted in any step held.
  const listed = counted ? cols[0]!.reduce((m, x, i) => (i < rows && x > m ? x : m), 0) : 0;
  let j = 0;
  let last = NaN;
  let lastAt = -Infinity;
  for (let i = 0; i < n; i += 1) {
    const start = time[i]!;
    const end = time[i + 1] ?? Infinity;
    while (j < rows && stamps[j]! < start) j += 1;
    const first = j;
    const o = cols[0]![j]!;
    let [h, l, c, v, b, fewest] = [-Infinity, Infinity, NaN, 0, 0, Infinity];
    for (; j < rows && stamps[j]! < end; j += 1) {
      h = Math.max(h, cols[1]![j]!);
      l = Math.min(l, cols[2]![j]!);
      c = cols[3]![j]!;
      v += cols[4]![j]!;
      b += cols[5]![j]!;
      if (counted) fewest = Math.min(fewest, cols[0]![j]!);
    }
    const count = j - first;
    const put = (f: number, value: number) => (out[at + f * n + i] = value);
    if (kind.startsWith('depth')) {
      // The last book by the bar's end, for at most a bar and five minutes.
      if (j && start - stamps[j - 1]! <= (time[1] ?? time[0]!) - time[0]! + 5 * MINUTE) cols.forEach((c, f) => put(f, c[j - 1]!));
      continue;
    }
    if (counted) {
      // The server emits a row only when it has observations, including in its first partial bucket.
      if (count === 0) continue;
      // The fewest venues counted, those listing the coin; then the last close and the
      // average of the averages, or the volume summed.
      put(0, fewest);
      put(1, listed);
      const close = kind === 'cvd-volume' ? b : totals ? v : c;
      put(2, kind === 'basis' ? cols[2]![j - 1] ?? NaN : close);
      put(3, close);
      put(4, totals ? close : v / count);
      continue;
    }
    if (sums) {
      if (count > 0 || Math.min(end, lastOpen + 1) > since) {
        for (let f = 0; f < 5; f += 1) put(f, count > 0 ? v : 0);
        put(5, count > 0 ? b : 0);
      }
      continue;
    }
    if (count > 0 && Number.isFinite(c)) {
      [o, h, l, c].forEach((x, f) => put(f, x));
      if (mean) put(4, v / count);
      [last, lastAt] = [c, start];
    } else if (kind !== 'dvol' && Number.isFinite(last) && start - lastAt <= CARRY_MS) {
      for (let f = 0; f < 4; f += 1) put(f, last);
      if (mean) put(4, last);
    }
  }
}

const emptySteps: Steps = { time: [], cols: [[], [], [], [], [], []], since: Infinity };
/** OI subscribers and both projections of the same CVD response share their feed. */
type Feed = ReturnType<typeof openFeed>;
const sharedFeeds = /* @__PURE__ */ new Map<string, Feed>();

function openFeed(kind: ServedKind, step: number, url: string, key: string, boundary: number) {
  const readers = new Set<Served>();
  let steps = emptySteps;
  /** Accepted coverage and the oldest step wanted. Keep the demand across an unsuccessful request. */
  let first = Infinity;
  let wanted = Infinity;
  let loading = false;
  let backfill = 0;
  let timer: ReturnType<typeof setInterval> | undefined;

  async function load(): Promise<void> {
    // Each request, including a top-up, commits before the next range is chosen.
    if (loading || timer === undefined) return;
    loading = true;
    const deeper = wanted < first;
    const from = deeper ? wanted : steps.time.at(-1) ?? first;
    // OI calibrates venue joins over the response range. Re-read the union when extending it.
    const replace = deeper && kind === 'oi';
    const to = deeper && !replace && first < Infinity ? Math.min(Date.now(), Math.ceil(first / boundary) * boundary) : 0;
    try {
      const res = await fetch(`${url}&from=${from}${to ? `&to=${to}` : ''}`);
      if (!res.ok) return;
      const body = await res.json();
      // This feed instance is retired when its last reader leaves. A late body has no readers.
      if (timer === undefined) return;
      const got = stepsOf(kind, body);
      steps = replace ? got : to ? merge(got, steps) : merge(steps, got);
      if (deeper) first = from;
      // When the server finishes filling behind the live cursor, refresh that range once.
      if (body.backfill > backfill) {
        if (to || from > wanted) first = Infinity;
        backfill = body.backfill;
      }
      for (const reader of readers) reader.due(steps);
    } catch {
      // Keep coverage where it was and retry the missing range on the next poll.
      return;
    } finally {
      loading = false;
    }
    if (wanted < first) void load();
  }

  return {
    step,
    readers,
    get steps() {
      return steps;
    },
    cover(reach: number): void {
      const now = Date.now();
      const edge = now - Math.min(KEPT_MS, step * MAX_STEPS);
      const from = Math.floor(Math.max(reach, Math.ceil(edge / HOUR) * HOUR) / step) * step;
      if (from >= wanted) return;
      wanted = from;
      timer ??= setInterval(load, REFRESH_MS);
      void load();
    },
    release(reader: Served): void {
      readers.delete(reader);
      if (readers.size) return;
      clearInterval(timer);
      timer = undefined;
      if (key) sharedFeeds.delete(key);
    },
  };
}

/** One recorded series, followed for as long as a script reads it. */
export class Served {
  private feed?: Feed;
  private readonly venues: string;

  constructor(
    private readonly kind: ServedKind,
    private readonly coin: string,
    readonly due: (steps: Steps) => void,
    venues: string[] = [],
    private readonly agg?: Aggregation,
  ) {
    this.venues = kind === 'oi' ? [...new Set(venues.length ? venues : OI_VENUES.filter((_, i) => OI_ALL & (1 << i)))].sort().join(',').replace('hyperliquid-usd', '$&,hyperliquid-xyz') : venues.join(',');
  }

  get steps(): Steps {
    return this.feed?.steps ?? emptySteps;
  }

  /**
   * Its bars at `time`, into `out` at `at`: loaded first, back to `reach` (the oldest bar the chart's history
   * is loading to) where that is further, when they are not what it holds already.
   */
  columns(time: Float64Array, out: Float64Array, at: number, reach = Infinity, until = Infinity): void {
    const n = time.length;
    if (n > 1) {
      const step = stepFor(time[n - 1]! - time[n - 2]!, this.kind);
      // Daily DVOL and basis are compact in the archive: all of it at once, not again as the chart fills.
      const whole = step === DAY && (this.kind === 'dvol' || this.kind === 'basis');
      this.follow(step, whole ? 0 : Math.min(time[0]!, reach));
    }
    foldSteps(this.kind, this.steps, time, out, at, until - (this.feed?.step ?? 0));
  }

  /** Steps of `step` held from `first` on: asked for the first time, or for those before the ones held. */
  follow(step: number, first: number): void {
    if (step !== this.feed?.step) {
      this.stop();
      const { kind, coin, venues, agg } = this;
      const path = kind === 'funding' && venues ? 'funding-venues'
        : kind === 'oi' ? 'open-interest'
        : kind.startsWith('longshort') ? 'long-short'
        : kind.startsWith('liq') ? 'liquidation-history'
        : kind.split('-')[0];
      const markets = path === 'depth' || path === 'trades' ? `&of=${encodeURIComponent(kind)}` : (venues ? `&venues=${venues}` : '') + (agg ? `&${kind === 'basis' ? 'tenor' : 'agg'}=${agg}` : '') + (kind === 'premium-usd' ? '&measure=usd' : '');
      const url = `/api/${path}?coin=${encodeURIComponent(coin)}&step=${step}${markets}`;
      const key = kind === 'oi' || path === 'cvd' ? url : '';
      let feed = sharedFeeds.get(key);
      if (!feed) {
        // The archive uses a coarse row only if all of it fits. Include the
        // rest of that UTC day and deduplicate any overlap with held steps.
        const boundary = path === 'premium' || path === 'funding-venues' ? step : DAY;
        feed = openFeed(kind, step, url, key, boundary);
        if (key) sharedFeeds.set(key, feed);
      }
      this.feed = feed;
      feed.readers.add(this);
      if (feed.steps !== emptySteps) this.due(feed.steps);
    }
    this.feed?.cover(first);
  }

  stop(): void {
    this.feed?.release(this);
    this.feed = undefined;
  }
}

/** The `oi` study's open interest: the server's summed candles over the study's venues, as a served series. */
type OiSteps = [time: Float64Array, open: Float64Array, high: Float64Array, low: Float64Array, close: Float64Array];

export class OpenInterestFeed {
  private key = '';
  private served: Served | null = null;

  constructor(private readonly apply: (steps: OiSteps) => void) {}

  private publish = (steps: Steps) => {
    this.apply([steps.time, ...steps.cols.slice(0, 4)].map((c) => Float64Array.from(c)) as OiSteps);
  };

  /** Follow `coin` from `firstBar` on (the oldest the chart's history is loading to), or stop when `venues` is null. */
  follow(coin: string, barMs: number, firstBar: number, venues: number | null): void {
    if (venues === null || !Number.isFinite(firstBar)) return this.stop();
    const step = stepFor(barMs);
    const key = `${coin}|${step}|${venues}`;
    if (key !== this.key) {
      this.stop();
      this.key = key;
      this.served = new Served('oi', coin, this.publish, OI_VENUES.filter((_, i) => venues & (1 << i)));
    }
    this.served!.follow(step, firstBar);
  }

  stop(): void {
    if (!this.served) return;
    this.served.stop();
    this.served = null;
    this.key = '';
    this.publish(emptySteps);
  }
}

/** The coin a chart's market trades, as the server names it: its listing's base, else its symbol's. */
export function servedCoin(base: string | undefined, symbol: string): string {
  return (base ?? coinOf(symbol)).toUpperCase().replace(/[^A-Z0-9]/g, '');
}

/** What `name` reads, the chart's coin where it names none; null where it names nothing the server records. */
export function serve(name: string, chartCoin: string | null, due: () => void): Served | null {
  const read = readServed(name);
  const coin = read?.coin ?? chartCoin;
  return read && coin ? new Served(read.kind, coin, due, read.venues, read.agg) : null;
}
