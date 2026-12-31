// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * The prices on the trades' cards, read and kept: from this browser where it
 * has them, else asked of the exchange, a few requests to each at a time and the
 * card come to last first; one scrolled past before its turn is not asked for.
 * The next ones down are asked for ahead of their turn, while none in sight
 * waits (`warm`). A closed trade's are asked for once. Where the browser keeps no database, a
 * private window say, they last as long as the page.
 */
import { intervalMs, pageLimit, rowsIn } from '../engine/exchange-rest';
import { marketInterval } from '../engine/intervals';
import { parseMarket } from '../lib/markets';
import { isClosed, type Trade } from './model';
import { lengthsFor, paidOf, spanOf, tradedOn, traceOf, type Paid, type Span, type Trace } from './trace';

type Show = (trace: Trace | null) => void;
/** An open trade's line is read again when it is come back to this much later. */
const FRESH_MS = 5 * 60_000;
const AT_ONCE = 3;
/** Of those, how many may be for cards not in sight yet: the rest are kept for one that is. */
const AHEAD_AT_ONCE = 2;
/** An exchange that did not answer is not asked ahead for this long. */
const REST_MS = 60_000;

const memory = new Map<string, Trace | null>();
const viewers = new Map<string, Set<Show>>();

let opened: Promise<IDBDatabase | null> | null = null;
/** Its name is in lib/owner too, which lets go of it as the account signs out. */
function open(): Promise<IDBDatabase | null> {
  opened ??= new Promise((resolve) => {
    if (typeof indexedDB === 'undefined') return resolve(null);
    const req = indexedDB.open('tradoor-journal', 1);
    req.onupgradeneeded = () => void req.result.createObjectStore('traces');
    req.onsuccess = () => {
      req.result.onversionchange = () => req.result.close();
      resolve(req.result);
    };
    req.onerror = () => resolve(null);
    req.onblocked = () => resolve(null);
  });
  return opened;
}

/** Seconds from the first point, and prices in single precision: more than a card can show. */
type Kept = { from: number; at: Uint32Array; price: Float32Array } | null;

async function stored(key: string): Promise<Trace | null | undefined> {
  const db = await open();
  if (!db) return undefined;
  return new Promise((resolve) => {
    try {
      const req = db.transaction('traces').objectStore('traces').get(key);
      req.onsuccess = () => {
        const k = req.result as Kept | undefined;
        resolve(k ? { at: Array.from(k.at, (s) => k.from + s * 1000), price: Array.from(k.price) } : k);
      };
      req.onerror = () => resolve(undefined);
    } catch {
      resolve(undefined);
    }
  });
}

async function store(key: string, trace: Trace | null): Promise<void> {
  const db = await open();
  const from = trace?.at[0] ?? 0;
  const kept: Kept = trace && { from, at: Uint32Array.from(trace.at, (ms) => Math.round((ms - from) / 1000)), price: Float32Array.from(trace.price) };
  try {
    db?.transaction('traces', 'readwrite').objectStore('traces').put(kept, key);
  } catch {
    // Full or closed: asked for again next time.
  }
}

/** From the exchange: the shortest bars it still has of then, where the trade was at their prices. Throws where it did not answer,
 *  which is not to have none. */
export async function ask(market: string, span: Span, paid: readonly Paid[]): Promise<Trace | null> {
  const ref = parseMarket(market);
  if (!ref || ref.venue === 'index') return null;
  const own = (length: string) => marketInterval(market, ref.venue, length);
  const page = pageLimit(ref);
  for (const length of new Set(lengthsFor(span, page, (l) => intervalMs(own(l))).map(own))) {
    const ms = intervalMs(length);
    const start = Math.floor(span.from / ms) * ms;
    const rows = await rowsIn(ref, length, { start, end: Math.min(Date.now(), span.to) }, Math.min(page, Math.ceil((span.to - start) / ms) + 1));
    const trace = traceOf(rows, ms, span);
    // Longer bars are for a time the exchange has no short ones of, not for prices that are another market's.
    if (trace) return tradedOn(rows, ms, paid) ? trace : null;
  }
  return null;
}

interface Job {
  key: string;
  trade: Trade;
  span: Span;
}
interface Line {
  busy: number;
  waiting: Job[];
  /** Those not in sight yet, the nearest first. */
  ahead: Job[];
  restUntil: number;
}
const lines = new Map<string, Line>();
const lineOf = (t: Trade): Line => {
  const venue = t.market.split(/[-:]/)[0]!;
  const line = lines.get(venue) ?? { busy: 0, waiting: [], ahead: [], restUntil: 0 };
  lines.set(venue, line);
  return line;
};
/** Being asked for now: a card come to meanwhile is told with it, not asked for twice. */
const going = new Set<string>();
function next(line: Line): void {
  while (line.busy < AT_ONCE) {
    let job = line.waiting.pop();
    // Scrolled past before its turn: asked for again if it is come back to.
    while (job && !viewers.get(job.key)?.size) job = line.waiting.pop();
    job ??= line.busy < AHEAD_AT_ONCE && Date.now() >= line.restUntil ? line.ahead.shift() : undefined;
    if (!job) return;
    line.busy++;
    void bring(line, job).finally(() => (line.busy--, next(line)));
  }
}

/** One trade's prices: kept here, or asked of the exchange. */
async function bring(line: Line, { key, trade, span }: Job): Promise<void> {
  if (going.has(key)) return;
  if (memory.has(key)) return tell(key, memory.get(key)!);
  going.add(key);
  try {
    const had = await stored(key);
    const trace = had === undefined ? await ask(trade.market, span, paidOf(trade)) : had;
    memory.set(key, trace);
    // Not while the market is still on its way through what the card shows.
    if (had === undefined && Date.now() > span.to) void store(key, trace);
    tell(key, trace);
  } catch {
    // Not answered: the way from step to step for now, and asked again the next time it is seen.
    line.restUntil = Date.now() + REST_MS;
    tell(key, null);
  } finally {
    going.delete(key);
  }
}

/** Reads the prices of trades soon to be in sight, the nearest first; those named before and not begun are let go. */
export function warm(trades: readonly Trade[]): void {
  for (const line of lines.values()) line.ahead = [];
  for (const trade of trades) {
    const span = isClosed(trade) ? spanOf(trade, 0) : null;
    if (!span) continue;
    const key = keyOf(trade, span);
    if (!memory.has(key) && !going.has(key)) lineOf(trade).ahead.push({ key, trade, span });
  }
  for (const line of lines.values()) next(line);
}

function tell(key: string, trace: Trace | null): void {
  for (const show of viewers.get(key) ?? []) show(trace);
  viewers.delete(key);
}

async function load(key: string, t: Trade, span: Span): Promise<void> {
  const had = await stored(key);
  if (had !== undefined) {
    memory.set(key, had);
    return tell(key, had);
  }
  const line = lineOf(t);
  line.waiting.push({ key, trade: t, span });
  next(line);
}

/** Shows a trade's prices as soon as they are had, null where there are none. Called back, it is not looked at any more. */
export function watchTrace(t: Trade, now: number, show: Show): () => void {
  const span = spanOf(t, now);
  const known = span && memory.get(keyOf(t, span));
  if (!span || known !== undefined) {
    show(known ?? null);
    return () => {};
  }
  const key = keyOf(t, span);
  const all = viewers.get(key);
  if (all?.size) all.add(show);
  else {
    viewers.set(key, new Set([show]));
    void load(key, t, span);
  }
  return () => void viewers.get(key)?.delete(show);
}
const keyOf = (t: Trade, span: Span): string => [t.market, span.opened, t.status === 'open' ? `open${Math.floor(span.closed / FRESH_MS)}` : span.closed, t.entry].join('|');
