// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * The prices on the trades' cards, read and kept: from this browser where it
 * has them, else asked of the exchange, two requests to each at a time and the
 * card come to last first; one scrolled past before its turn is not asked for.
 * A closed trade's are asked for once. Where the browser keeps no database, a
 * private window say, they last as long as the page.
 */
import { intervalMs, pageLimit, rowsIn } from '../engine/exchange-rest';
import { marketInterval } from '../engine/intervals';
import { parseMarket } from '../lib/markets';
import type { Trade } from './model';
import { lengthsFor, paidOf, spanOf, tradedOn, traceOf, type Paid, type Span, type Trace } from './trace';

type Show = (trace: Trace | null) => void;
/** An open trade's line is read again when it is come back to this much later. */
const FRESH_MS = 5 * 60_000;
const AT_ONCE = 2;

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

interface Line {
  busy: number;
  waiting: (() => Promise<void>)[];
}
const lines = new Map<string, Line>();
function next(line: Line): void {
  while (line.busy < AT_ONCE && line.waiting.length > 0) {
    line.busy++;
    void line.waiting.pop()!().finally(() => (line.busy--, next(line)));
  }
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
  const venue = t.market.split(/[-:]/)[0]!;
  const line = lines.get(venue) ?? { busy: 0, waiting: [] };
  lines.set(venue, line);
  line.waiting.push(async () => {
    if (!viewers.get(key)?.size) return void viewers.delete(key);
    try {
      const trace = await ask(t.market, span, paidOf(t));
      memory.set(key, trace);
      // Not while the market is still on its way through what the card shows.
      if (Date.now() > span.to) void store(key, trace);
      tell(key, trace);
    } catch {
      // Not answered: the way from step to step for now, and asked again the next time it is seen.
      tell(key, null);
    }
  });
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
  if (all) all.add(show);
  else {
    viewers.set(key, new Set([show]));
    void load(key, t, span);
  }
  return () => void viewers.get(key)?.delete(show);
}
const keyOf = (t: Trade, span: Span): string => [t.market, span.opened, t.status === 'open' ? `open${Math.floor(span.closed / FRESH_MS)}` : span.closed, t.entry].join('|');
