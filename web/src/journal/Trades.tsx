// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * Every trade, as a statement reads: those still to play out on top, then the
 * rest by the day each closed, the latest first, with what the day made. One
 * is always open beside the list where the screen has the room, so going down
 * it and filling each in is a tap or two a trade; on a phone it opens over it.
 */
import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, untrack } from 'solid-js';
import { isTypingTarget } from '../app/ui';
import { tl, tlf } from '../lib/i18n';
import { Icon } from '../lib/icons';
import { symbolOf, venueLabel } from '../lib/markets';
import { entryOf, heldFor, inFocus, isClosed, isLive, localDay, outcome, plannedRR, pnl, PLAN, rMultiple, rText, sizeOf, stats, sumText, tagLabel, toFill, when, hasStop, hasTarget, type Focus, type Side as Way, type Trade } from './model';
import { setupsOf } from './FillIn';
import { Badge, clock, dayName, held, lev, manyTrades, Pick, pipsText, type PriceText, Side, sizeText, tone } from './parts';
import { tradePips } from './pips';
import { dateText, say } from './say';
import { tradePicture } from './picture';
import { STRATEGY_CARDS } from './strategies';
import { TradePanel } from './TradePanel';
import type { Said, Words } from './words';

type View = 'all' | 'fill' | 'open' | 'win' | 'loss' | 'even';
const VIEWS: [View, string][] = [
  ['all', 'All'],
  ['fill', 'To fill in'],
  ['open', 'Open'],
  ['win', 'Won'],
  ['loss', 'Lost'],
  ['even', 'Break-even'],
];
const SIDES = [
  ['all', 'Both'],
  ['long', 'Long'],
  ['short', 'Short'],
] as const;
export type Period = 'all' | '7' | '30' | '90';
export const PERIODS: [Period, string][] = [
  ['7', '7D'],
  ['30', '30D'],
  ['90', '90D'],
  ['all', 'All time'],
];
/** The trades of the last so many days; those still open are of now. */
export const inPeriod = (trades: Trade[], p: Period): Trade[] => (p === 'all' ? trades : trades.filter((t) => isLive(t) || when(t) >= Date.now() - Number(p) * 86_400_000));

/** A strategy as its card is named. */
const CARD = new Map(STRATEGY_CARDS.map((c) => [c.id, c.label]));
const strategyLabel = (s: string): string => (CARD.has(s) ? tl(CARD.get(s)!) : s);
const seen = (v: View, t: Trade): boolean => {
  if (v === 'all') return true;
  if (v === 'fill') return toFill(t);
  const o = outcome(t);
  return v === 'open' ? o === 'open' || o === 'planned' : o === v;
};

/** `Setup: Breakout`, what a press on the figures narrowed the list to. */
function focusName(f: Focus): string {
  if (f.by === 'day') return dayName(f.value);
  if (f.by === 'tag') return tl(tagLabel(f.value));
  return f.by === 'strategy' ? strategyLabel(f.value) : tl(f.value);
}

export function Trades(props: {
  trades: Trade[];
  price: PriceText;
  period: Period;
  onPeriod: (p: Period) => void;
  selected: number | null;
  onSelect: (id: number | null) => void;
  /** Room for a trade beside the list. */
  wide: boolean;
  focus: Focus | null;
  onUnfocus: () => void;
  said: (id: number) => Said | undefined;
  onSay: (id: number, words: Words) => void;
  onAgain: () => void;
  onChange: (t: Trade) => void;
  onEdit: (t: Trade) => void;
  onRemove: (id: number) => void;
  onChart: (trades: Trade[]) => void;
}) {
  const [view, setView] = createSignal<View>('all');
  const [side, setSide] = createSignal<'all' | Way>('all');
  const [query, setQuery] = createSignal('');
  let list: HTMLDivElement | undefined;
  // How long the open ones have been held, counting while there is one.
  const [now, setNow] = createSignal(Date.now());
  createEffect(() => {
    if (!props.trades.some((t) => t.status === 'open')) return;
    const timer = setInterval(() => !document.hidden && setNow(Date.now()), 15_000);
    onCleanup(() => clearInterval(timer));
  });
  const asOpened = untrack(() => setupsOf(props.trades));
  /** As they stood when the journal opened, and any named since after them. */
  const setups = createMemo(() => ({ known: asOpened.known, own: [...asOpened.own, ...setupsOf(props.trades).own.filter((s) => !asOpened.own.includes(s))] }));
  // The period, the focus, the side and the search narrow everything, the counts too; the view picks among what is left.
  const pool = createMemo(() => {
    const q = query().trim().toUpperCase();
    const f = props.focus;
    // A day pressed on the calendar is that day, whatever the period.
    return (f?.by === 'day' ? props.trades : inPeriod(props.trades, props.period)).filter(
      (t) => (!f || inFocus(t, f)) && (side() === 'all' || t.side === side()) && (!q || [t.market, t.strategy, t.notes, ...t.tags.map(tagLabel)].some((s) => s.toUpperCase().includes(q))),
    );
  });
  const counts = createMemo(() => {
    const c: Record<View, number> = { all: 0, fill: 0, open: 0, win: 0, loss: 0, even: 0 };
    for (const t of pool()) for (const [v] of VIEWS) if (seen(v, t)) c[v]++;
    return c;
  });
  /** The one being filled in stays listed until it is left, though it is filled in now. */
  const shown = createMemo(() => pool().filter((t) => seen(view(), t) || (view() === 'fill' && t.id === props.selected)));
  const live = createMemo(() => shown().filter(isLive).sort((a, b) => (b.openedAt ?? b.startAt) - (a.openedAt ?? a.startAt)));
  const days = createMemo(() => {
    const byDay = new Map<string, Trade[]>();
    for (const t of shown()) {
      if (isLive(t)) continue;
      const day = localDay(when(t));
      const same = byDay.get(day);
      if (same) same.push(t);
      else byDay.set(day, [t]);
    }
    return [...byDay.entries()].sort(([a], [b]) => (a < b ? 1 : -1)).map(([day, trades]) => ({ day, trades: trades.sort((a, b) => when(b) - when(a)), pnl: trades.reduce((s, t) => s + (pnl(t) ?? 0), 0) }));
  });
  const listed = createMemo(() => [...live(), ...days().flatMap((d) => d.trades)]);
  const s = createMemo(() => stats(shown()));
  /** Whether what is listed is one pair's with something entered to draw. */
  const drawable = createMemo(() => new Set(listed().map((t) => symbolOf(t.market))).size === 1 && tradePicture(listed(), Date.now()) !== null);

  const current = createMemo(() => props.trades.find((t) => t.id === props.selected));
  const at = createMemo(() => listed().findIndex((t) => t.id === props.selected));
  /** Beside the list there is always one: the first still to fill in, else the first. */
  createEffect(
    on([() => props.wide, () => current() === undefined, () => listed().length > 0], ([wide, none, any]) => {
      if (wide && none && any) props.onSelect((untrack(listed).find(toFill) ?? untrack(listed)[0]!).id);
    }),
  );
  const go = (t: Trade | undefined) => {
    if (!t) return;
    props.onSelect(t.id);
    queueMicrotask(() => list?.querySelector(`[data-trade="${t.id}"]`)?.scrollIntoView({ block: 'nearest' }));
  };
  const step = (by: 1 | -1) => go(listed()[at() < 0 ? 0 : at() + by]);
  /** The others still to fill in, the next one down first and round again from the top. */
  const waiting = createMemo(() => {
    const here = at();
    const all = listed();
    const next = [...all.slice(here + 1), ...all.slice(0, Math.max(0, here))].filter(toFill);
    return next.length > 0 ? next : pool().filter((t) => toFill(t) && t.id !== props.selected);
  });
  const onKey = (e: KeyboardEvent) => {
    if ((e.key !== 'ArrowUp' && e.key !== 'ArrowDown') || e.ctrlKey || e.metaKey || e.altKey || isTypingTarget(e.target) || document.querySelector('.backdrop') || props.selected === null) return;
    e.preventDefault();
    step(e.key === 'ArrowUp' ? -1 : 1);
  };
  onMount(() => window.addEventListener('keydown', onKey));
  onCleanup(() => window.removeEventListener('keydown', onKey));

  return (
    <div class="jt">
      <div class="jt-list" ref={list}>
        <div class="jt-top">
        <div class="jt-bar">
          <Pick items={VIEWS.filter(([v]) => (v !== 'even' && v !== 'fill') || counts()[v] > 0 || view() === v).map(([v, l]) => [v, say(l), counts()[v]] as const)} value={view()} label="Trades" onChange={setView} class="views" />
          <Pick items={SIDES} value={side()} label="Side" onChange={setSide} class="ways" />
          <Pick items={PERIODS} value={props.period} label="Period" onChange={props.onPeriod} class="period" />
          <label class="jt-search">
            <Icon name="search" size={12} />
            <input placeholder={tl('Search')} aria-label={tl('Search market, setup, tags and notes')} value={query()} onInput={(e) => setQuery(e.currentTarget.value)} />
          </label>
        </div>
        <div class="jt-sum num">
          <Show when={props.focus}>
            {(f) => (
              <button class="jx-btn jt-focus" aria-label={tlf('Show every trade, not only {0}', focusName(f()))} data-tip="Show every trade again" onClick={() => props.onUnfocus()}>
                <span>{focusName(f())}</span>
                <Icon name="close" size={10} />
              </button>
            )}
          </Show>
          <dl>
            <For
              each={
                [
                  ['Net P&L', sumText(s().totalPnl), tone(s().totalPnl)],
                  ['Win rate', s().closed > 0 ? `${s().winRate.toFixed(0)}%` : '—'],
                  ['Profit factor', s().profitFactor === null ? '—' : s().profitFactor!.toFixed(2)],
                  ['Average trade', s().closed > 0 ? sumText(s().expectancy) : '—', tone(s().expectancy)],
                  ['Average hold', s().avgHold === null ? '—' : held(s().avgHold!)],
                ] as [string, string, string?][]
              }
            >
              {([k, v, c]) => (
                <div>
                  <dt>{tl(k)}</dt>
                  <dd class={c}>{v}</dd>
                </div>
              )}
            </For>
          </dl>
          <Show when={drawable()}>
            <button class="jx-btn" data-tip="Draw these trades on the chart, each where it was entered and closed" onClick={() => props.onChart(listed())}>
              <Icon name="linechart" size={12} />
              <span>{tl('All on the chart')}</span>
            </button>
          </Show>
        </div>
        <div class="jh-cols" aria-hidden="true">
          <span>{tl('Time')}</span>
          <span>{tl('Side')}</span>
          <span>{say('Market')}</span>
          <span>{tl('Entry → exit')}</span>
          <span>{say('Held')}</span>
          <span>{tl('Setup and tags')}</span>
          <span>R</span>
          <span>P&L</span>
        </div>
        </div>
        <Show when={live().length > 0}>
          <section class="jh-day">
            <header class="jh-dayhead">
              <span class="jh-dayname">{tl('Open and planned')}</span>
            </header>
            <For each={live()}>{(t) => <Row trade={t} price={props.price} now={now()} on={t.id === props.selected} onSelect={props.onSelect} />}</For>
          </section>
        </Show>
        <For each={days()}>
          {(d) => (
            <section class="jh-day">
              <header class="jh-dayhead">
                <span class="jh-dayname">{dayName(d.day)}</span>
                <span class="grow" />
                <Show when={d.trades.length > 1}>
                  <span class="dim">{manyTrades(d.trades.length)}</span>
                  <span class={`num jh-daypnl ${tone(d.pnl)}`}>{sumText(d.pnl)}</span>
                </Show>
              </header>
              <For each={d.trades}>{(t) => <Row trade={t} price={props.price} now={now()} on={t.id === props.selected} onSelect={props.onSelect} />}</For>
            </section>
          )}
        </For>
        <Show when={listed().length === 0}>
          <p class="jh-none dim">{view() === 'fill' ? tl('Every trade is filled in.') : tl('No trades match.')}</p>
        </Show>
      </div>
      <Show when={current()}>
        {(t) => (
          <aside class="jt-side" aria-label={tl('The trade')}>
            <TradePanel
              trade={t()}
              setups={setups()}
              price={props.price}
              now={now()}
              said={props.said(t().id)}
              left={waiting().length}
              before={at() > 0}
              after={at() < listed().length - 1}
              onStep={step}
              onNext={() => go(waiting()[0])}
              onSay={props.onSay}
              onAgain={props.onAgain}
              onChange={props.onChange}
              onEdit={props.onEdit}
              onRemove={props.onRemove}
              onChart={props.onChart}
              onClose={() => props.onSelect(null)}
            />
          </aside>
        )}
      </Show>
    </div>
  );
}

/** One trade on a line: when, which way, where, in and out, for how long, what was said of it, what it made. */
export function Row(props: { trade: Trade; price: PriceText; now: number; on: boolean; onSelect: (id: number) => void; dated?: boolean }) {
  const t = () => props.trade;
  const done = () => !isLive(t());
  const p = (v: number | null) => props.price(t().market, v);
  const r = () => rMultiple(t());
  /** Where people count in them, a trade reads in pips; its R is a press away. */
  const pips = () => tradePips(t());
  const ms = () => heldFor(t(), props.now);
  const at = () => (done() ? when(t()) : (t().openedAt ?? t().startAt));
  return (
    <button class={`jh-row ${outcome(t())}`} classList={{ on: props.on }} data-trade={t().id} aria-current={props.on} onClick={() => props.onSelect(t().id)}>
      <span class="jh-time num dim">{props.dated ? <>{dateText('short', new Date(at()))}<span class="jh-clock"> {clock(at())}</span></> : clock(at())}</span>
      <Side side={t().side} />
      <span class="jh-market">
        <b>{symbolOf(t().market)}</b>
        <span class="dim">{venueLabel(t().market)}</span>
        <Show when={t().synced?.endsWith(':testnet')}>
          <span class="jh-test">
            <span>{tl('testnet')}</span>
          </span>
        </Show>
      </span>
      <span class="jh-prices num">
        {p(entryOf(t()))}
        <Show when={done()} fallback={<span class="dim jh-size"> · {sizeText(sizeOf(t()), 3)} · {lev(t().leverage)}</span>}>
          <span class="dim"> → </span>
          {p(t().exit)}
        </Show>
      </span>
      <span class="jh-held num" classList={{ run: t().status === 'open' }} aria-label={ms() === null ? undefined : tlf('Held {0}', held(ms()!))}>
        {ms() === null ? '' : held(ms()!)}
      </span>
      <span class="jh-said">
        <Show when={t().strategy || (props.dated && t().tags.length === 0)}>
          <span class="jh-strategy" classList={{ none: !t().strategy }}>{t().strategy ? strategyLabel(t().strategy) : tl('No setup')}</span>
        </Show>
        <For each={t().tags}>
          {(g) => (
            <span class={`jh-tag ${g === PLAN ? 'good' : 'slip'}`}>
              <span>{tl(tagLabel(g))}</span>
            </span>
          )}
        </For>
        <Show when={t().notes}>
          <span class="jh-note" role="img" aria-label={tl('Has notes')}>
            <Icon name="text" size={11} />
          </span>
        </Show>
        <Show when={toFill(t())}>
          <span class="jh-fill">
            <span>{tl('Fill in')}</span>
          </span>
        </Show>
      </span>
      <span class="jh-r num dim">{done() ? (pips() !== null ? pipsText(pips()!) : r() === null ? '' : rText(r())) : hasStop(t()) && hasTarget(t()) ? `${plannedRR(t()).toFixed(1)} RR` : ''}</span>
      <span class="jh-pnl num">
        <Show when={isClosed(t())} fallback={<Badge trade={t()} />}>
          {sumText(pnl(t()))}
        </Show>
      </span>
    </button>
  );
}
