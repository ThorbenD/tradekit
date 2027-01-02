// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** A Three-Drives entry window and its reference levels. */
import { createMemo, createResource, createSignal, onCleanup, type Accessor } from 'solid-js';
import type { Style } from './drawing-style';
import { formatPrice } from './format';
import type { EntryMode, ShownPattern } from './pattern-entry';
import { CHART_THEME, readableOn, UI_THEME } from './theme';
import { barStart, tfMs } from './timeframes';

export type Side = 'bear' | 'bull';
export interface Levels {
  tp: number[];
  sl: number;
}
export interface Bars {
  time: ArrayLike<number>;
  open: ArrayLike<number>;
  high: ArrayLike<number>;
  low: ArrayLike<number>;
  close: ArrayLike<number>;
}
export interface ZoneInput {
  side: Side;
  entry: number;
  enteredAt: number;
  levels: Levels;
  limit?: { price: number; from?: number; until: number | null } | null;
  mode?: EntryMode;
  timeframe?: string;
  barMs: number;
  bars?: Bars | null;
  closed?: CandleEdge;
  forming?: CandleEdge;
  price?: number | null;
  now?: number;
  hitUntil?: number;
  settled?: boolean;
  outcomeAt?: number;
}
export interface EntryZone {
  side: Side;
  reference: number;
  oneToOne: number;
  from: number;
  until: number;
  ended: boolean;
  referenceLabel: 'Limit' | 'Entry';
  levels: Levels;
}
export interface Part {
  kind: string;
  points: { time: number; price: number }[];
  label: string | null;
  style: Style;
}

const NEUTRAL = UI_THEME.find((t) => t.name === 'ui.text')!.value;
const CHART_TEXT = CHART_THEME.find((t) => t.name === 'text')!.value;
const CHART_BACKGROUND = CHART_THEME.find((t) => t.name === 'background')!.value;
const WINDOW_BARS = 12;

/** Risk:reward to TP2 from `price`; null where either side of it is gone. */
export function riskReward(side: Side, price: number, levels: Levels): number | null {
  const dir = side === 'bear' ? -1 : 1;
  const reward = dir * (levels.tp[1]! - price);
  const risk = dir * (price - levels.sl);
  return reward > 0 && risk > 0 ? reward / risk : null;
}

export function entryZone(z: ZoneInput): EntryZone | null {
  const dir = z.side === 'bear' ? -1 : 1;
  const { limit, levels, mode, barMs, bars, settled } = z;
  const atOrPast = (a: number, b: number) => dir * (a - b) >= 0;
  const fromLimit = !!limit && (mode === 'wait' || dir * (z.entry - limit.price) > 0);
  const reference = fromLimit ? limit.price : z.entry;
  const oneToOne = (levels.sl + levels.tp[1]!) / 2;
  const from = z.enteredAt;
  const planned = limit?.until ?? from + WINDOW_BARS * barMs;
  if (!atOrPast(oneToOne, reference) || planned <= from) return null;

  let until = Math.min(planned, z.hitUntil ?? Infinity);
  if (settled && z.outcomeAt != null && z.outcomeAt > from) until = Math.min(until, z.outcomeAt);
  let ended = !!settled || z.hitUntil != null;
  const tp1 = levels.tp[0]!;
  let waiting = mode === 'wait';
  let first = true;
  const limitPrice = limit?.price ?? z.entry;
  let enteredWithin = mode === 'touch' || mode === 'fill';
  const finish = (t: number) => {
    until = Math.min(until, t + barMs);
    ended = true;
    return true;
  };
  const reached = (time: number, open: number, high: number, low: number) => {
    if (time < from || time >= until) return false;
    const skipTp = enteredWithin && first && (time === from || (bars?.time[0] ?? Infinity) <= from);
    first = false;
    const [withMove, against] = dir === 1 ? [high, low] : [low, high];
    if (waiting) {
      // The server checks the open for TP1, then the open and extreme for a fill.
      if (atOrPast(open, tp1)) return finish(time);
      if (!atOrPast(limitPrice, against)) return atOrPast(withMove, tp1) && finish(time);
      if (settled) return true;
      waiting = false;
      return atOrPast(levels.sl, against) && finish(time);
    }
    return (atOrPast(levels.sl, against) || (!skipTp && atOrPast(withMove, tp1))) && finish(time);
  };
  let done = false;
  if (bars) {
    for (let i = 0; i < bars.time.length; i++) {
      const t = bars.time[i]!;
      if (t < from) {
        // A limit already crossed at the scan close starts on the next bar, like a scan entry.
        if (mode === 'fill' && from <= (limit?.from ?? -Infinity) && t + barMs === from) enteredWithin = !atOrPast(limitPrice, bars.close[i]!);
        continue;
      }
      if (t >= until) break;
      const b = z.closed?.time === t ? z.closed : undefined;
      done = reached(t, b?.open ?? bars.open[i]!, b?.high ?? bars.high[i]!, b?.low ?? bars.low[i]!);
      if (done) break;
    }
  }
  const last = bars?.time[(bars?.time.length ?? 0) - 1] ?? -Infinity;
  for (const b of done ? [] : [z.closed && z.closed.time > last ? z.closed : undefined, z.forming]) {
    if (b && reached(b.time, b.open, b.high, b.low)) break;
  }
  const { now, price } = z;
  if (!z.forming && now != null && price != null && now >= from && now < until) {
    reached(barStart(now, z.timeframe ?? '4h'), price, price, price);
  }
  return { side: z.side, reference, oneToOne, from, until, ended, referenceLabel: fromLimit ? 'Limit' : 'Entry', levels };
}

export function zoneParts(z: EntryZone, text = NEUTRAL, precision?: number): Part[] {
  const edge = (price: number, label: string | null, style: Style = {}): Part => ({
    kind: 'trendline', points: [{ time: z.from, price }, { time: z.until, price }], label,
    style: { color: text, width: 1, textColor: text, ...style },
  });
  const reference = `${z.referenceLabel} ${formatPrice(z.reference, precision)}`;
  if (z.reference === z.oneToOne) return [edge(z.reference, reference)];
  const short = z.side === 'bear';
  const lower = short ? z.oneToOne : z.reference;
  return [{
    kind: 'rect', points: [{ time: z.from, price: z.reference }, { time: z.until, price: z.oneToOne }],
    label: null, style: { color: '#00000000', width: 1, fillOn: true, fill: `${text}1a` },
  }, edge(z.reference, short ? reference : null), edge(z.oneToOne, short ? null : '1:1 TP2', { dash: 'dashed' }), {
    // A flat transparent rectangle places the lower caption below its edge.
    kind: 'rect', points: [{ time: z.from, price: lower }, { time: z.until, price: lower }],
    label: short ? '1:1 TP2' : reference, style: { color: '#00000000', fillOn: false, textColor: text },
  }];
}

export function rrPart(z: EntryZone, price: number | null, now: number, text = NEUTRAL, background = CHART_BACKGROUND): Part | null {
  if (price === null || z.ended || now < z.from || now >= z.until) return null;
  const tp1 = z.levels.tp[0]!;
  if (z.side === 'bear' ? price <= tp1 : price >= tp1) return null;
  const rr = riskReward(z.side, price, z.levels);
  if (rr === null) return null;
  const dimmed = z.side === 'bear' ? price < z.oneToOne : price > z.oneToOne;
  return { kind: 'horizontal', points: [{ time: z.from, price }], label: `R:R ${rr.toFixed(1)}`,
    // At the plot's right end, by the price axis: the left end is where the chart's logo sits.
    style: { color: '#00000000', labelRight: true, textColor: dimmed ? `${text}a6` : text, textBg: `${background}cc` } };
}

/** Re-evaluate the half-open interval at its boundaries, even on a quiet feed. */
export function watchWindowClock(from: number, until: number, tick: (now: number) => void): () => void {
  let timer: ReturnType<typeof setTimeout>;
  const schedule = (now: number) => {
    const next = now < from ? from : until;
    if (now < next) timer = setTimeout(() => {
      const at = Date.now();
      tick(at);
      schedule(at);
    }, Math.min(next - now, 2_147_483_647));
  };
  schedule(Date.now());
  return () => clearTimeout(timer);
}

/** A pattern's side in the colours the chart gives a short and a long. */
const PATTERN_COLOR = { bear: '#f23645', bull: '#089981' } as const;
const FOUR_HOURS = 4 * 3_600_000;

/**
 * A pattern from the Signal panel as drawings: the line through its first two
 * drives carried a little past the third, each drive ringed and numbered, and
 * its trade with the window to enter it in (`entry-zone`).
 */
function patternParts(p: ShownPattern, zone: Part[] | null, text: string): Part[] {
  const [first, second, third] = p.drives;
  if (!first || !second || !third) return [];
  const color = PATTERN_COLOR[p.side];
  const slope = (second.price - first.price) / (second.at - first.at);
  const end = third.at + Math.max(2, Math.round((third.at - first.at) * 0.12 / FOUR_HOURS)) * FOUR_HOURS;
  return [
    { kind: 'trendline', points: [{ time: first.at, price: first.price }, { time: end, price: first.price + slope * (end - first.at) }], label: null, style: { color: '#d1d4dc', width: 1.5 } },
    ...p.drives.map((d, i) => ({ kind: 'circle', points: [{ time: d.at, price: d.price }], label: String(i + 1), style: { color, width: 2, textColor: color, fill: `${color}26` } })),
    // The trade, from where it was entered: take-profits green, the stop red.
    ...(p.levels && p.enteredAt != null
      ? [...p.levels.tp.map((price, i) => ({ price, label: `TP${i + 1}`, color: '#089981' })), { price: p.levels.sl, label: 'SL', color: '#f23645' }].map((l) => ({
          kind: 'ray',
          points: [{ time: p.enteredAt!, price: l.price }],
          label: l.label,
          style: { color: l.color, width: 1, dash: 'dashed', textColor: l.color, priceLabels: true },
        }))
      : []),
    // Where to enter, and until when; without one, the limit entry across the two days it waits.
    ...(zone ?? []),
    ...(!zone && p.limit?.until != null && p.limit.until > p.limit.from
      ? [{ kind: 'trendline', points: [{ time: p.limit.from, price: p.limit.price }, { time: p.limit.until, price: p.limit.price }], label: `Limit ${formatPrice(p.limit.price)}`, style: { color: text, width: 1, textColor: text } }]
      : []),
  ];
}

export interface CandleEdge {
  time: number;
  open: number;
  high: number;
  low: number;
}

interface CandleUpdate {
  market: string;
  timeframe: string;
  price: number;
  precision?: number;
  closed?: CandleEdge;
  forming?: CandleEdge;
}

/**
 * The market's live price from the chart it is open on, whatever that chart's timeframe: a chart linked to
 * the Signal panel keeps its own timeframe, and a price is the same on every one.
 */
export function livePrice(market: string, tail: CandleUpdate | undefined): number | null {
  return tail?.market === market && Number.isFinite(tail.price) ? tail.price : null;
}

/** The bar `time` as live prices show it: a new bar from its first price, or the one seen so far widened. */
export function observe(seen: CandleEdge | undefined, time: number, price: number): CandleEdge {
  return seen?.time === time ? { ...seen, high: Math.max(seen.high, price), low: Math.min(seen.low, price) } : { time, open: price, high: price, low: price };
}

/**
 * The pattern's bar `time` (`barMs` long, the one now forming) as a chart of another timeframe shows it:
 * its price, and the extremes of the chart's bars that are all from within it, so a high or low between
 * two prices counts: a closed bar wholly inside, and the forming bar if it opened within, however long
 * (a day's bar opened with the pattern's four hours holds only those so far). A bar opened before it
 * may have its extremes from before, and is left to the pattern bar's shorter bars (`early`).
 */
export function widen(seen: CandleEdge | undefined, time: number, barMs: number, b: CandleUpdate): CandleEdge {
  let next = observe(seen, time, b.price);
  const ms = tfMs(b.timeframe);
  for (const e of [b.closed, b.forming]) {
    if (!e || e.time < time || e.time >= time + barMs || (e === b.closed && e.time + ms > time + barMs)) continue;
    next = { time, open: e.time === time ? e.open : next.open, high: Math.max(next.high, e.high), low: Math.min(next.low, e.low) };
  }
  return next;
}

/** The pattern's bar `time` from its shorter bars `sub` so far, the part before the pattern was opened; with what live prices showed since. */
export function early(sub: Bars | null | undefined, time: number, barMs: number, seen: CandleEdge | undefined): CandleEdge | undefined {
  let edge: CandleEdge | undefined;
  const n = sub?.time.length ?? 0;
  for (let i = 0; i < n; i++) {
    const t = sub!.time[i]!;
    if (t < time || t >= time + barMs) continue;
    edge = edge ? { ...edge, high: Math.max(edge.high, sub!.high[i]!), low: Math.min(edge.low, sub!.low[i]!) } : { time, open: sub!.open[i]!, high: sub!.high[i]!, low: sub!.low[i]! };
  }
  if (!edge || seen?.time !== time) return seen?.time === time ? seen : edge;
  return { time, open: edge.open, high: Math.max(edge.high, seen.high), low: Math.min(edge.low, seen.low) };
}

/** How long after a shorter bar's close it is read: the exchange has it by then. */
const SUB_LAG_MS = 15_000;

/** A length of bar to read a pattern bar's part so far from, if it has one. */
function shorter(barMs: number): string | null {
  return barMs > FOUR_HOURS ? '1h' : barMs > 300_000 ? '5m' : null;
}

/**
 * History with the bar live prices are on taken out and given as the forming bar, widened by what the
 * history had of it: so it is reached once, with the extremes from before the pattern was opened too.
 */
export function withForming(bars: Bars | null, seen: CandleEdge | undefined): { bars: Bars | null; forming: CandleEdge | undefined } {
  if (!seen) return { bars, forming: undefined };
  const n = bars?.time.length ?? 0;
  const i = n && bars!.time[n - 1] === seen.time ? n - 1 : n;
  if (!bars || i === n) return { bars, forming: seen };
  const cut = <T extends ArrayLike<number>>(a: T) => Array.prototype.slice.call(a, 0, i) as number[];
  return {
    bars: { time: cut(bars.time), open: cut(bars.open), high: cut(bars.high), low: cut(bars.low), close: cut(bars.close) },
    forming: { time: seen.time, open: bars.open[i]!, high: Math.max(bars.high[i]!, seen.high), low: Math.min(bars.low[i]!, seen.low) },
  };
}

/** Reactive geometry for a single opening of a pattern, owned by that opening. */
export function watchPattern(p: ShownPattern, tail: Accessor<CandleUpdate | undefined>, theme: Accessor<Record<string, string>>, load: (market: string, timeframe: string, bars: number, from: number) => Promise<Bars>) {
  const timeframe = p.timeframe ?? '4h';
  const barMs = tfMs(timeframe);
  const { entry, enteredAt, levels } = p;
  const input = entry != null && enteredAt != null && levels ? { ...p, entry, enteredAt, levels, timeframe, barMs } : null;
  const plan = input && entryZone(input);
  const latest = () => {
    const b = tail();
    return b?.market === p.market && b.timeframe === timeframe ? b : undefined;
  };
  // A chart on another timeframe: the pattern's bar is kept from that chart's live prices and its bars
  // within, over the same bar's shorter bars so far and the history, both read again at each new bar.
  let seen: CandleEdge | undefined;
  const observed = createMemo(() => {
    const b = tail();
    if (!plan || latest() || b?.market !== p.market || !Number.isFinite(b.price)) return seen;
    seen = widen(seen, barStart(Date.now(), timeframe), barMs, b);
    return seen;
  });
  // Read again a little after each of its shorter bars closes, whatever the chart's own bars show.
  const sub = shorter(barMs);
  const [before] = createResource(
    () => {
      const time = plan && sub && !latest() ? observed()?.time : undefined;
      return time == null ? false : `${time}:${barStart(Date.now() - SUB_LAG_MS, sub!)}`;
    },
    (key) => {
      const time = Number(key.split(':')[0]);
      return load(p.market, sub!, Math.ceil(barMs / tfMs(sub!)) + 1, time).catch(() => null);
    },
  );
  const [history] = createResource(
    () => plan ? latest()?.closed?.time ?? observed()?.time ?? 0 : false,
    () => load(p.market, timeframe, Math.max(3, Math.min(2000, Math.ceil((Date.now() - plan!.from) / barMs) + 2)), plan!.from - barMs).catch(() => null),
  );
  const [clock, setClock] = createSignal(Date.now());
  if (plan && !plan.ended) onCleanup(watchWindowClock(plan.from, plan.until, setClock));
  const background = () => (theme().background ?? CHART_BACKGROUND).slice(0, 7);
  const text = createMemo(() => {
    const color = theme()['ui.text'] ?? NEUTRAL;
    return (readableOn(color, background()) ? color : theme().text ?? CHART_TEXT).slice(0, 7);
  });
  let hitUntil: number | undefined;
  const zone = createMemo(() => {
    if (!plan || !input) return null;
    const tail = latest();
    const mixed = tail ? null : withForming(history.latest ?? null, early(before.latest, observed()?.time ?? NaN, barMs, observed()));
    const next = entryZone({ ...input, bars: mixed ? mixed.bars : history.latest, closed: tail?.closed, forming: tail ? tail.forming : mixed?.forming, hitUntil });
    if (next?.ended) hitUntil = next.until;
    return next;
  }, null, { equals: (a, b) => a === b || (a != null && b != null && a.until === b.until && a.ended === b.ended) });
  const precision = createMemo(() => latest()?.precision);
  const drawings = createMemo(() => {
    const z = zone();
    return patternParts(p, z && zoneParts(z, text(), precision()), text());
  });
  const rr = createMemo(() => {
    const z = zone();
    const price = livePrice(p.market, tail());
    return z && rrPart(z, price ?? null, Math.max(clock(), Date.now()), text(), background());
  });
  return {
    pattern: p,
    drawings,
    rr,
    ready: () => !plan || (!history.loading && history.latest !== undefined && !(before.loading && before.latest === undefined)),
    until: plan?.until ?? p.limit?.until ?? enteredAt ?? p.drives.at(-1)?.at ?? 0,
    barMs,
  };
}
