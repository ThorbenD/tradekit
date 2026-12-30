// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** Data for the POC of a finished origin candle. Loaded only for scripts that draw one. */
import type { Cols } from './cols.ts';

export type Origin = readonly [start: number, duration: number, volume: number, low: number, high: number];
type Level = [price: number, buy: number, sell: number];
type CandleSeries = { timeframe: string; cols: Pick<Cols, 'time' | 'volume' | 'low' | 'high'> };
type Result = { price: number; measured: boolean };
type Entry = { origin: Origin; status: 'queued' | 'reading' | 'done'; result?: Result };
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const CONCURRENT = 3;
const DURATIONS = [900_000, 3_600_000, 14_400_000, 86_400_000];
const TIMEFRAMES = ['15m', '1h', '4h', '1d'];

export function sourceOrigins(keys: number[], series: readonly CandleSeries[], until: number): Origin[] {
  const found: Origin[] = [];
  for (const key of keys) {
    const packed = -key - 1;
    const slot = packed % 4;
    const start = Math.floor(packed / 4);
    const duration = DURATIONS[slot]!;
    if (start + duration > until) continue;
    const cols = series.find((s) => s.timeframe === TIMEFRAMES[slot])?.cols;
    const i = cols?.time.indexOf(start) ?? -1;
    if (!cols || i < 0) continue;
    const [volume, low, high] = [cols.volume[i]!, cols.low[i]!, cols.high[i]!];
    if (volume > 0 && high > low && Number.isFinite(volume + low + high)) found.push([start, duration, volume, low, high]);
  }
  return found;
}

export function footprintRequest(market: string, [start, duration]: Origin): string {
  const query = `market=${encodeURIComponent(market)}&from=${start}&to=${start + duration - 1}`;
  return duration < HOUR ? `/api/footprint?${query}` : `/api/footprint/history?${query}&bar=${duration}&unit=coins&ticks=1`;
}

function comparable(total: number, volume: number): boolean {
  return volume > 0 && Math.abs(total - volume) <= volume * 0.02;
}

export function recordedPoc([, , volume, low, high]: Origin, tick: number, levels: Iterable<Level>): number | undefined {
  if (!(tick > 0 && Number.isFinite(tick))) return;
  const traded = new Map<number, number>();
  let total = 0;
  for (const [price, buy, sell] of levels) {
    const weight = buy + sell;
    if (!Number.isFinite(price + weight) || weight <= 0) continue;
    const row = Math.round(price / tick);
    total += weight;
    if (price > high || price + tick < low) continue;
    traded.set(row, weight + (traded.get(row) ?? 0));
  }
  if (!comparable(total, volume)) return;
  let best = Infinity;
  let most = 0;
  for (const [row, weight] of traded) {
    if (weight > most || (weight === most && row < best)) {
      best = row;
      most = weight;
    }
  }
  if (most > 0) return Math.max(low, Math.min(high, (best + 0.5) * tick));
}

/** Spread each minute's volume evenly over the price rows it traded in. */
function estimatedPoc(high: number[], low: number[], volume: number[]): number | undefined {
  const steps = 999;
  const bottom = Math.min(...low);
  const top = Math.max(...high);
  const step = (top - bottom) / steps;
  if (!(step > 0)) return Number.isFinite(bottom) ? bottom : undefined;
  const rows = new Float64Array(steps + 1);
  const at = (p: number) => Math.min(steps, Math.floor((p - bottom) / step + 1e-9));
  for (let i = 0; i < volume.length; i++) {
    const first = at(low[i]!);
    const last = at(high[i]!);
    const share = volume[i]! / (last - first + 1);
    for (let row = first; row <= last; row++) rows[row]! += share;
  }
  const most = Math.max(...rows);
  if (!(most > 0)) return;
  const ties = Array.from(rows.keys()).filter((i) => rows[i]! >= most * (1 - 1e-12));
  return bottom + ties[Math.floor(ties.length / 2)]! * step;
}

async function json<T>(path: string): Promise<T | undefined> {
  const response = await fetch(path, { signal: AbortSignal.timeout(15_000) });
  if (response.ok) return response.json() as Promise<T>;
}

let recordedMarkets: Promise<Map<string, number>> | undefined;

export async function loadRecordedPoc(market: string, origin: Origin): Promise<number | undefined> {
  recordedMarkets ??= json<{ markets: { market: string; tick: number }[] }>('/api/footprint/markets')
    .then((r) => new Map(r?.markets.map(({ market, tick }) => [market, tick])))
    .catch(() => {
      recordedMarkets = undefined;
      return new Map<string, number>();
    });
  const tick = (await recordedMarkets).get(market);
  if (!tick) return;
  const [start, duration] = origin;
  const path = footprintRequest(market, origin);
  if (duration < HOUR) {
    const answer = await json<{ tick: number; bars: { at: number; levels: Level[] }[] }>(path);
    if (answer) return recordedPoc(origin, answer.tick, answer.bars.filter(({ at }) => at >= start && at < start + duration).flatMap(({ levels }) => levels));
  } else {
    const answer = await json<{ grid: number; bars: { time: number; levels: Level[] }[] }>(path);
    const bar = answer?.bars.find(({ time }) => time === start);
    if (bar) return recordedPoc(origin, tick, bar.levels);
  }
}

interface Host {
  recorded(origin: Origin): Promise<number | undefined>;
  minutes(start: number, end: number): Promise<Cols>;
  due(): void;
}

export class OriginPocFeed {
  private readonly held = new Map<number, Entry>();
  private reading = 0;

  constructor(private readonly host: Host) {}

  read(keys: number[], series: readonly CandleSeries[], until: number): void {
    this.want(sourceOrigins(keys, series, until));
  }

  want(origins: Iterable<Origin>): void {
    const kept = new Set<number>();
    for (const origin of origins) {
      const key = -(4 * origin[0] + DURATIONS.indexOf(origin[1]) + 1);
      kept.add(key);
      if (!this.held.get(key)?.origin.every((value, i) => value === origin[i])) {
        this.held.set(key, { origin, status: 'queued' });
      }
    }
    for (const key of this.held.keys()) if (!kept.has(key)) this.held.delete(key);
    this.drain();
  }

  columns(until = Infinity): Cols | undefined {
    const ready = [...this.held].filter(([, { origin, result }]) => result && origin[0] + origin[1] <= until).sort(([a], [b]) => a - b);
    if (!ready.length) return;
    const time = Float64Array.from(ready, ([key]) => key);
    const price = Float64Array.from(ready, ([, e]) => e.result!.price);
    const measured = Float64Array.from(ready, ([, e]) => Number(e.result!.measured));
    // These negative keys precede actual minute timestamps in Frost's intrabar input.
    return { time, high: price, low: price, volume: measured, open: price, close: price, buy: measured };
  }

  private drain(): void {
    for (const [key, entry] of this.held) {
      if (this.reading >= CONCURRENT) break;
      if (entry.status !== 'queued') continue;
      entry.status = 'reading';
      this.reading++;
      const active = () => this.held.get(key) === entry;
      void this.load(entry.origin, active).catch(() => undefined).then((result) => {
        this.reading--;
        if (active()) {
          entry.status = 'done';
          entry.result = result;
          if (result) this.host.due();
        }
        this.drain();
      });
    }
  }

  private async load(origin: Origin, active: () => boolean): Promise<Result | undefined> {
    const [start, span, volume] = origin;
    const recorded = await this.host.recorded(origin).catch(() => undefined);
    if (!active()) return;
    if (recorded !== undefined) return { price: recorded, measured: true };
    const end = start + span;
    const high: number[] = [];
    const low: number[] = [];
    const weights: number[] = [];
    let total = 0;
    for (let from = start; active() && from < end; ) {
      const cols = await this.host.minutes(from, end);
      let next = from;
      for (let i = 0; i < cols.time.length; i++) {
        const t = cols.time[i]!;
        if (t < next || t >= end) continue;
        next = t + MINUTE;
        const weight = cols.volume[i]!;
        if (!(weight > 0 && Number.isFinite(cols.high[i]! + cols.low[i]! + weight) && cols.high[i]! >= cols.low[i]!)) continue;
        high.push(cols.high[i]!);
        low.push(cols.low[i]!);
        weights.push(weight);
        total += weight;
      }
      if (next === from) break;
      from = next;
    }
    if (!comparable(total, volume)) return;
    const price = estimatedPoc(high, low, weights);
    if (price !== undefined) return { price: Math.max(origin[3], Math.min(origin[4], price)), measured: false };
  }
}
