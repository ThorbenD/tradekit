// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** The small pieces the journal's pages share: words for times and sizes, a trade's marks, a chip, a field. */
import { For, type JSX, Show } from 'solid-js';
import { tl, tlf } from '../lib/i18n';
import { symbolOf } from '../lib/markets';
import { Slider } from '../trade/Slider';
import { entryOf, localDay, outcome, sizeOf, stamp, STATUS_LABEL, type Trade } from './model';
import { pipsNumber } from './pips';
import { dateText, say } from './say';

/** A price as its market quotes it. */
export type PriceText = (market: string, v: number | null) => string;

export const tone = (v: number | null): string => (v === null || v === 0 ? '' : v > 0 ? 'bull' : 'bear');
/** Fills that put coins in; the rest take them out. */
export const IN: ReadonlySet<string> = new Set(['entry', 'add']);

/** `Today`, `Yesterday`, else `Tuesday 28 October`, with the year when it is not this one. */
export function dayName(day: string): string {
  if (day === localDay(Date.now())) return tl('Today');
  if (day === localDay(Date.now() - 86_400_000)) return tl('Yesterday');
  const [y, m, d] = day.split('-').map(Number) as [number, number, number];
  return dateText(y === new Date().getFullYear() ? 'day' : 'full', new Date(y, m - 1, d));
}

/** `14:05` in this browser's time. */
export const clock = (ms: number): string => stamp(ms).slice(6);
/** `28 Dec 14:05`. */
export const moment = (ms: number): string => `${dateText('short', new Date(ms))} ${clock(ms)}`;

/** `6h 07m`, `3d 4h`, `25m`, `40s`. */
export function held(ms: number): string {
  if (ms < 60_000) return `${Math.max(0, Math.floor(ms / 1000))}s`;
  const m = Math.max(0, Math.round(ms / 60_000));
  if (m < 60) return `${m}m`;
  if (m < 1440) return `${Math.floor(m / 60)}h ${String(m % 60).padStart(2, '0')}m`;
  return `${Math.floor(m / 1440)}d ${Math.floor((m % 1440) / 60)}h`;
}

/** `0.25`, `1,234`: a size in coins, as short as it reads; whole coins are never rounded. */
export const sizeText = (q: number, digits = 5): string => q.toLocaleString('en-US', Math.abs(q) < 10 ** (digits - 1) ? { maximumSignificantDigits: digits } : { maximumFractionDigits: 0 });
/** `10×`. */
export const lev = (x: number): string => `${x > 0 ? +x.toFixed(1) : 1}×`;
/** `+35.2 pips`. */
export const pipsText = (v: number, sign = true): string => tlf('{0} pips', pipsNumber(v, sign));
/** `BTC` of BTCUSDT: what a trade's size is counted in. */
export const coinOf = (market: string): string => symbolOf(market).replace(/(USDT|USDC|USD)$/, '') || 'units';
export const manyTrades = (n: number): string => (n === 1 ? tl('1 trade') : tlf('{0} trades', n));

/** `Bitget` of `bitget:live`. */
export const venueName = (from: string): string => {
  const v = from.split(':')[0] ?? '';
  return v ? v[0]!.toUpperCase() + v.slice(1) : 'trading';
};

/** Which way it went, or that it came to nothing, in a box of its colour. */
export const Box = (props: { kind: 'long' | 'short' | 'even' }) => (
  <span class={`jy-box ${props.kind}`}>
    <span>{props.kind === 'even' ? say('Break-even') : props.kind === 'long' ? tl('Long') : tl('Short')}</span>
  </span>
);
/** What a sum is against the margin, `+18.0%`; null where the trade has none. */
export function onMargin(t: Trade, made: number | null): string | null {
  const margin = marginOf(t);
  return made === null || !(margin > 0) ? null : `${made > 0 ? '+' : made < 0 ? '−' : ''}${Math.abs((made / margin) * 100).toFixed(1)}%`;
}
/** What all that was put in took up, before leverage. */
export const marginOf = (t: Trade): number => (sizeOf(t) * entryOf(t)) / (t.leverage > 0 ? t.leverage : 1);

/** How a trade stands where its money does not say it: still open, planned, even, called off. */
export function Badge(props: { trade: Trade }) {
  const tip = () => (props.trade.synced ? 'The exchange’s fills decide this one' : props.trade.auto ? (props.trade.tracked ? 'Price decides this one' : 'Kept by hand: this market’s prices are not read here') : 'Set by hand');
  return (
    <span class={`jh-badge ${outcome(props.trade)}`} data-tip={tip()}>
      <span>{say(STATUS_LABEL[props.trade.status])}</span>
    </span>
  );
}

/** One of a few answers, a tap to pick and a tap to take back. */
export function Chip(props: { on: boolean; label: string; tip?: string; kind?: 'good' | 'slip' | 'own'; onClick: () => void; children?: JSX.Element }) {
  return (
    <button type="button" class={`jc ${props.kind ?? ''}`} classList={{ on: props.on }} aria-pressed={props.on} data-tip={props.tip} onClick={() => props.onClick()}>
      {props.children}
      <span>{tl(props.label)}</span>
    </button>
  );
}

/** One of a row of choices. */
export function Pick<T extends string>(props: { items: readonly (readonly [T, string, number?])[]; value: T; label: string; onChange: (id: T) => void; class?: string }) {
  return (
    <div class={`js-pick ${props.class ?? ''}`} role="radiogroup" aria-label={tl(props.label)}>
      <For each={props.items}>
        {([id, label, count]) => (
          <button type="button" role="radio" class={id} classList={{ on: props.value === id }} aria-checked={props.value === id} onClick={() => props.onChange(id)}>
            <span>{tl(label)}</span>
            <Show when={count !== undefined}>
              <span class="count">{count}</span>
            </Show>
          </button>
        )}
      </For>
    </div>
  );
}

/** A number typed in a form, with what it comes to under it. */
export function Field(props: { label: string; value: string; onInput: (v: string) => void; hint?: string; tone?: string; placeholder?: string; focus?: boolean; children?: JSX.Element; under?: JSX.Element }) {
  return (
    <label class="jd-field">
      <span class="jd-label">
        {tl(props.label)}
        {props.children}
      </span>
      <input
        class="jr-in num"
        inputmode="decimal"
        autocomplete="off"
        placeholder={tl(props.placeholder)}
        value={props.value}
        onInput={(e) => props.onInput(e.currentTarget.value)}
        onFocus={(e) => e.currentTarget.select()}
        ref={(el) => props.focus && queueMicrotask(() => el.focus())}
      />
      {props.under}
      <Show when={props.hint}>
        <span class={`jd-hint num ${props.tone ?? 'dim'}`}>{props.hint}</span>
      </Show>
    </label>
  );
}

/** A share of the position by the slider the order panels have, beside the box it can be typed in. */
export const ShareSlider = (props: { pct: number; label: string; onPct: (pct: number) => void }) => (
  <Slider value={Math.min(1, Math.max(0, props.pct / 100 || 0))} set={(f) => props.onPct(f * 100)} text={`${Number((props.pct || 0).toFixed(1))}%`} label={props.label} marks />
);

/** One on a line with its name: a figure that belongs to the rows above it. */
export function Mini(props: { label: string; value: string; onInput: (v: string) => void }) {
  return (
    <label class="jd-mini">
      <span class="jd-label">{tl(props.label)}</span>
      <input class="jr-in num" inputmode="decimal" autocomplete="off" value={props.value} onInput={(e) => props.onInput(e.currentTarget.value)} onFocus={(e) => e.currentTarget.select()} />
    </label>
  );
}

/** How far a price is from the entry, `+1.20%`. */
export function fromEntry(p: number, e: number): string | undefined {
  if (!(p > 0 && e > 0)) return undefined;
  const pct = ((p - e) / e) * 100;
  return `${pct > 0 ? '+' : pct < 0 ? '−' : ''}${Math.abs(pct).toFixed(2)}%`;
}
