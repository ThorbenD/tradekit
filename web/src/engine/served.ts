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
 * - `dvol`: Deribit volatility index OHLC; a missing candle stays empty.
 * - `basis~front|next`: quarterly futures basis in percent per year. Close
 *   is the last sample, weighted by the venues' USD open interest.
 *
 * Bars a day or longer are read in days, which reach back as far as the
 * server keeps.
 */
import { coinOf, oiHeld } from './open-interest';

export type ServedKind = 'oi' | 'funding' | 'liquidations' | 'liquidations-usd' | 'longshort' | 'longshort-binance' | 'longshort-bybit' | 'longshort-okx' | 'volume' | 'volume-usd' | 'premium' | 'premium-usd' | 'cvd' | 'dvol' | 'basis';
type Aggregation = 'avg' | 'oi' | 'front' | 'next';

const NAME = /^(oi|funding|liquidations(?:-usd)?|longshort(?:-binance|-bybit|-okx)?|volume(?:-usd)?|premium(?:-usd)?|cvd|dvol|basis)(?::([A-Z0-9]+))?(?:@([a-z,-]+))?(?:~(avg|oi|front|next))?$/;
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
  const none = time.map(() => Number.NaN);
  const col = (k: string) => (got[k] as number[] | undefined) ?? none;
  if (kind === 'liquidations' || kind === 'liquidations-usd') {
    const [long, short] = kind === 'liquidations' ? [col('long'), col('short')] : [col('longUsd'), col('shortUsd')];
    return { time, cols: [none, none, none, none, long.map((l, i) => l + short[i]!), short], since: (got.since as number | null) ?? Infinity };
  }
  if ('avg' in got || kind === 'basis') {
    const close = col('close').map((v) => v ?? Number.NaN);
    return { time, cols: [col('venues'), none, none, close, col('avg').map((v) => v ?? Number.NaN), none], since: (got.since as number | null) ?? (kind === 'basis' ? -Infinity : Infinity), counted: true };
  }
  if (isVolume(kind)) {
    const v = col(kind === 'cvd' ? 'delta' : kind === 'volume' ? 'base' : 'quote');
    return { time, cols: [col('venues'), none, none, none, v, none], since: (got.since as number | null) ?? Infinity, counted: true };
  }
  if (kind.startsWith('longshort')) {
    const one = kind.split('-')[1];
    const exchanges = one ? [one] : ['binance', 'bybit', 'okx'];
    const long = time.map((_, i) => {
      const read = exchanges.map((e) => (got[e] as (number | null)[] | undefined)?.[i]).filter((v): v is number => typeof v === 'number');
      return read.length > 0 ? read.reduce((a, b) => a + b, 0) / read.length : Number.NaN;
    });
    const ratio = long.map((l) => (l < 100 ? l / (100 - l) : Number.NaN));
    return { time, cols: [ratio, ratio, ratio, ratio, long, none], since: -Infinity };
  }
  return { time, cols: [col('open'), col('high'), col('low'), col('close'), kind === 'funding' ? col('mean') : none, none], since: -Infinity };
}

/** `newer` in place of `older` from its first step on. */
function merge(older: Steps, newer: Steps): Steps {
  if (newer.time.length === 0) return { ...older, since: Math.min(older.since, newer.since) };
  let keep = older.time.findIndex((t) => t >= newer.time[0]!);
  if (keep < 0) keep = older.time.length;
  return { ...older, time: [...older.time.slice(0, keep), ...newer.time], cols: older.cols.map((c, f) => [...c.slice(0, keep), ...newer.cols[f]!]), since: Math.min(older.since, newer.since) };
}

/**
 * The steps folded into bars opening at `time` (each running to the next),
 * written into `out` at `at`, a column of `n` after another.
 */
export function foldSteps(kind: ServedKind, steps: Steps, time: Float64Array, out: Float64Array, at: number): void {
  const n = time.length;
  const sums = kind === 'liquidations' || kind === 'liquidations-usd';
  const totals = isVolume(kind);
  // The venues that list the coin: the most counted in any step held.
  const listed = steps.counted ? steps.cols[0]!.reduce((m, x) => (x > m ? x : m), 0) : 0;
  let j = 0;
  let last = Number.NaN;
  let lastAt = -Infinity;
  for (let i = 0; i < n; i += 1) {
    const start = time[i]!;
    const end = i + 1 < n ? time[i + 1]! : Infinity;
    while (j < steps.time.length && steps.time[j]! < start) j += 1;
    const first = j;
    let [o, h, l, c, v, b] = [Number.NaN, -Infinity, Infinity, Number.NaN, 0, 0];
    const [open, high, low, close, volume, buy] = steps.cols;
    while (j < steps.time.length && steps.time[j]! < end) {
      if (j === first) o = open![j]!;
      else if (steps.counted) o = Math.min(o, open![j]!);
      h = Math.max(h, high![j]!);
      l = Math.min(l, low![j]!);
      c = close![j]!;
      v += volume![j]!;
      b += buy![j]!;
      j += 1;
    }
    const count = j - first;
    const put = (f: number, value: number) => (out[at + f * n + i] = value);
    if (steps.counted) {
      if (count === 0 || start < steps.since) continue;
      // The fewest venues counted, those listing the coin; then the last close and the
      // average of the averages, or the volume summed.
      put(0, o);
      put(1, listed);
      const close = totals ? v : c;
      put(2, close);
      put(3, close);
      put(4, totals ? v : v / count);
      continue;
    }
    if (sums) {
      if (count > 0 || end > steps.since) {
        for (let f = 0; f < 5; f += 1) put(f, count > 0 ? v : 0);
        put(5, count > 0 ? b : 0);
      }
      continue;
    }
    if (count > 0 && Number.isFinite(c)) {
      [o, h, l, c].forEach((x, f) => put(f, x));
      if (averaged(kind)) put(4, v / count);
      [last, lastAt] = [c, start];
    } else if (kind !== 'dvol' && Number.isFinite(last) && start - lastAt <= CARRY_MS) {
      for (let f = 0; f < 4; f += 1) put(f, last);
      if (averaged(kind)) put(4, last);
    }
  }
}

/** One recorded series, followed for as long as a script reads it. */
export class Served {
  steps: Steps = { time: [], cols: [[], [], [], [], [], []], since: Infinity };
  private key = '';
  private timer: ReturnType<typeof setInterval> | undefined;
  private request = 0;
  private drop = (): unknown => 0;
  /** The open interest of a pane it reads from, while it does; undefined when it asks for its own. */
  private bound: unknown;

  constructor(
    readonly kind: ServedKind,
    private readonly coin: string,
    private readonly due: () => void,
    private readonly venues: string[] = [],
    private readonly agg?: Aggregation,
  ) {}

  /** Its bars at `time`, into `out` at `at`: loaded first, when they are not what it follows already. */
  columns(time: Float64Array, out: Float64Array, at: number): void {
    this.cover(time);
    foldSteps(this.kind, this.steps, time, out, at);
  }

  private cover(time: Float64Array): void {
    const n = time.length;
    if (n < 2) return;
    const kind = this.kind;
    const basis = kind === 'basis';
    const step = stepFor(time[n - 1]! - time[n - 2]!, kind);
    const edge = Math.max(Date.now() - KEPT_MS, Date.now() - step * MAX_STEPS);
    // At daily resolution the archive is compact. Load it once as the chart fills.
    const first = step === DAY && (basis || kind === 'dvol') ? 0 : time[0]!;
    const from = Math.max(first, Math.ceil(edge / HOUR) * HOUR);
    const key = `${step}|${Math.floor(from / step)}`;
    // The open interest a pane of the chart follows already: read from it, and run again as it fills;
    // the pane folded or opened again, its own fetch or the pane's anew.
    const held = kind === 'oi' ? oiHeld.get(`${this.coin}|${step}|${this.venues.join(',')}`) : undefined;
    if (key === this.key && held === this.bound) return;
    this.stop();
    this.key = key;
    this.bound = held;
    if (held) {
      const take = () => {
        if (held.got) this.steps = stepsOf('oi', held.got as never);
        this.due();
      };
      held.seen.add(take);
      this.drop = () => held.seen.delete(take);
      return take();
    }
    const perVenue = this.venues.length > 0;
    const path = kind === 'funding' && perVenue ? 'funding-venues'
      : kind === 'oi' ? 'open-interest'
      : kind.startsWith('longshort') ? 'long-short'
      : kind.startsWith('liq') ? 'liquidation-history'
      : kind.split('-')[0];
    const markets = (perVenue ? `&venues=${this.venues.join(',')}` : '') + (this.agg ? `&${basis ? 'tenor' : 'agg'}=${this.agg}` : '') + (kind === 'premium-usd' ? '&measure=usd' : '');
    const load = async (since: number, tail: boolean) => {
      const req = ++this.request;
      try {
        const res = await fetch(`/api/${path}?coin=${this.coin}&step=${step}&from=${since}${markets}`);
        if (!res.ok) return;
        const body = await res.json();
        // Checked once the body is in, so an older answer never overwrites a newer one.
        if (req !== this.request) return;
        const got = stepsOf(kind, body);
        this.steps = tail ? merge(this.steps, got) : got;
        this.due();
      } catch {
        // The server away: what it had stays, and it asks again next time.
      }
    };
    void load(from, false);
    this.timer = setInterval(() => {
      const t = this.steps.time;
      void load(t.length > 0 ? t[t.length - 1]! : from, t.length > 0);
    }, REFRESH_MS);
  }

  stop(): void {
    clearInterval(this.timer);
    this.drop();
    this.timer = undefined;
    this.key = '';
    this.request += 1;
  }
}

/** The coin a chart's market trades, as the server names it: its listing's base, else its symbol's. */
export function servedCoin(base: string | undefined, symbol: string): string {
  return (base ?? coinOf(symbol)).toUpperCase().replace(/[^A-Z0-9]/g, '');
}

/** What `name` reads, the chart's coin where it names none; null where it names nothing the server records. */
