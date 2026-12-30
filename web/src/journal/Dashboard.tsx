// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * What the trades add up to, on one page read from the top: what was made and the
 * curve that led there, four figures, then in two even columns the winners beside
 * the losers, the month day by day, where it was made and how it was traded, and
 * the latest of it. Green and red are money's alone. Every row, day and trade
 * opens in the list.
 */
import { createMemo, createSignal, For, type JSX, Show } from 'solid-js';
import { tl, tlf, tlx } from '../lib/i18n';
import { Icon } from '../lib/icons';
import { symbolOf } from '../lib/markets';
import { readPref, writePref } from '../lib/prefs';
import { smoothPath } from './curve';
import { byTag, dailyPnl, deepestFall, equityCurve, groupBy, holdRank, isClosed, KEYS, localDay, money, niceTicks, NO_STRATEGY, plus, pnl, rText, stamp, stats, sumText, tagLabel, toFill, when, type Focus, type Group, type Stats, type Trade } from './model';
import { coinOf, held, manyTrades, Pick, pipsText, type PriceText, tone } from './parts';
import { dailyPips, pipsNumber } from './pips';
import { dateText } from './say';
import { STRATEGY_CARDS } from './strategies';
import { inPeriod, PERIODS, Row, type Period } from './Trades';

/** A panel: its name, what goes with it at the end of that line, and what it holds. */
function Box(props: { title: string; class?: string; side?: JSX.Element; children: JSX.Element }) {
  return (
    <section class={`jb ${props.class ?? ''}`}>
      <header class="jb-head">
        <h3>{tl(props.title)}</h3>
        <span class="grow" />
        {props.side}
      </header>
      <div class="jb-body">{props.children}</div>
    </section>
  );
}

/** A few words in a box, the figures put in them (`{0}`) brighter than the rest. */
function Pill(props: { said: string; values: readonly (string | number)[] }) {
  return (
    <span class="jx-pill">
      <span>
        <For each={props.said.split(/(\{\d\})/)}>{(part) => (/^\{\d\}$/.test(part) ? <b>{props.values[Number(part[1])]}</b> : part)}</For>
      </span>
    </span>
  );
}

const LATEST = 5;
const dayMonth = (ms: number): string => dateText('short', new Date(ms));
const hold = (ms: number | null): string => (ms === null ? '—' : held(ms));

export function Dashboard(props: { trades: Trade[]; price: PriceText; period: Period; onPeriod: (p: Period) => void; onFocus: (f: Focus) => void; onFill: () => void; onTrade: (id: number) => void; onAll: () => void }) {
  const list = createMemo(() => inPeriod(props.trades, props.period));
  const s = createMemo(() => stats(list()));
  const latest = createMemo(() => list().filter(isClosed).sort((a, b) => when(b) - when(a)).slice(0, LATEST));
  const counts = () => [s().closed, s().open, s().planned];
  const curve = createMemo(() => equityCurve(list()));
  const fall = createMemo(() => deepestFall(curve()));
  /** `23 Dec to 26 Dec`: from the high to the bottom of the deepest fall. */
  const fell = () => {
    const [c, f] = [curve(), fall()];
    if (!f) return tl('none yet');
    const [a, b] = [dayMonth(f.from < 0 ? startOf(c) : c[f.from]!.at), dayMonth(c[f.to]!.at)];
    return a === b ? a : tlf('{0} to {1}', a, b);
  };
  const figure = (name: string, tip: string, value: string, sub: string, c = '') => (
    <section class="jb jx-kpi" data-tip={tip}>
      <span class="jx-cap">{tl(name)}</span>
      <span class={`jx-value num ${c}`} style={{ '--n': value.length }}>
        {value}
      </span>
      <span class="jx-sub num">{sub}</span>
    </section>
  );
  return (
    <div class="jx">
      <section class="jb jx-hero">
        <div class="jx-made">
          <div class="jx-made-in" data-tip="What every closed trade made together, fees off">
            <span class="jx-cap">{tl('Net P&L')}</span>
            <span class={`jx-big num ${tone(s().totalPnl)}`} style={{ '--n': money(s().totalPnl).length }}>
              {money(s().totalPnl)}
            </span>
            <div class="jx-pills num">
              <div>
                {/* Said as one line in the catalog, a pill each here; none for what there is none of. */}
                <For each={tl('{0} closed · {1} open · {2} planned').split(' · ')}>
                  {(said, i) => (
                    <Show when={i() === 0 || !said.includes(`{${i()}}`) || counts()[i()]! > 0}>
                      <Pill said={said} values={counts()} />
                    </Show>
                  )}
                </For>
              </div>
              <Show when={s().avgHold !== null}>
                <Pill said={`${tl('Average hold')} {0}`} values={[hold(s().avgHold)]} />
              </Show>
              <Show when={s().withR > 0}>
                <Pill said={tl('{0} over {1} with a stop')} values={[rText(s().totalR), manyTrades(s().withR)]} />
              </Show>
            </div>
          </div>
          <Pick items={PERIODS} value={props.period} label="Period" onChange={props.onPeriod} />
        </div>
        <Show when={s().closed > 0} fallback={<p class="jh-none dim">{tl('Nothing closed in this period.')}</p>}>
          <Equity curve={curve()} fall={fall()} />
        </Show>
      </section>
      <Show when={s().closed > 0}>
        <div class="jx-kpis">
          {figure('Win rate', 'Trades that made money, of those closed', `${s().winRate.toFixed(0)}%`, s().breakEven > 0 ? listed(tlf('{0} won · {1} lost · {2} even', s().wins, s().losses, s().breakEven)) : tlf('{0} of {1} trades', s().wins, s().closed))}
          {figure('Profit factor', 'What the winners made for each dollar the losers lost; above 1 is making money', s().profitFactor === null ? '—' : s().profitFactor!.toFixed(2), tl('Made for each $1 lost'))}
          {figure('Average trade', 'What a trade makes on average, in dollars and in what it risked', sumText(s().expectancy), s().withR > 0 ? tlf('{0} a trade', rText(s().avgR)) : tl('no stops set'), tone(s().expectancy))}
          {figure('Max drawdown', 'The deepest the running total has fallen from a high', s().maxDrawdown > 0 ? sumText(-s().maxDrawdown) : '—', fell(), s().maxDrawdown > 0 ? 'bear' : '')}
        </div>
        <div class="jx-grid">
          <Versus stats={s()} onTrade={props.onTrade} />
          <Calendar trades={list()} onDay={(day) => props.onFocus({ by: 'day', value: day })} />
          <Breakdown trades={list()} onFocus={props.onFocus} />
          <Slips trades={list()} onFocus={props.onFocus} onFill={props.onFill} />
        </div>
        <Box
          title="Latest trades"
          class="jx-latest"
          side={
            <button class="jx-link" onClick={() => props.onAll()}>
              <span>{tl('All trades')}</span>
            </button>
          }
        >
          <For each={latest()}>{(t) => <Row trade={t} price={props.price} now={0} on={false} dated onSelect={props.onTrade} />}</For>
        </Box>
      </Show>
    </div>
  );
}

/** `41 closed, 3 open, 6 planned`: figures one after another in a sentence, said in the catalog with dots between. */
const listed = (line: string): string => line.split(' · ').join(tl(', '));

/** The winners beside the losers: how many, what they made, on average and at most, and how long each was held. */
function Versus(props: { stats: Stats; onTrade: (id: number) => void }) {
  const s = () => props.stats;
  const parts = () => ([['up', s().wins], ['down', s().losses], ['even', s().breakEven]] as const).filter(([, n]) => n > 0);
  const streak = () => (s().streak === 0 ? '—' : tlf(s().streakKind === 'win' ? (s().streak > 1 ? '{0} wins' : '{0} win') : s().streak > 1 ? '{0} losses' : '{0} loss', s().streak));
  /** The one that made the most, or lost it: a press opens it. */
  const most = (t: Trade | null) => (
    <Show when={t} fallback="—">
      {(t) => (
        <button data-tip={tlf('{0}, {1}: open it', symbolOf(t().market), stamp(when(t())))} onClick={() => props.onTrade(t().id)}>
          <span>{sumText(pnl(t()))}</span> <small>{coinOf(t().market)}</small>
        </button>
      )}
    </Show>
  );
  const row = (name: string, won: JSX.Element, lost: JSX.Element) => (
    <tr>
      <th scope="row">
        <span>{tl(name)}</span>
      </th>
      <td>
        <span>{won}</span>
      </td>
      <td>
        <span>{lost}</span>
      </td>
    </tr>
  );
  return (
    <Box
      title="Wins and losses"
      side={
        <span class="jx-note num">
          {tl('Streak now')}: {streak()}
        </span>
      }
    >
      <div class="jx-meter" role="img" aria-label={tlf('{0} won, {1} lost, {2} even', s().wins, s().losses, s().breakEven)}>
        <For each={parts()}>{([k, n]) => <i class={k} style={{ 'flex-grow': n }} />}</For>
      </div>
      <table class="jx-vs num">
        <thead>
          <tr>
            <td />
            <th scope="col">
              <span>{tl('Won')}</span>
            </th>
            <th scope="col">
              <span>{tl('Lost')}</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {row('Trades', s().wins, s().losses)}
          {row('Total', s().wins > 0 ? sumText(s().grossProfit) : '—', s().losses > 0 ? sumText(-s().grossLoss) : '—')}
          {row('Average trade', s().wins > 0 ? sumText(s().avgWin) : '—', s().losses > 0 ? sumText(-s().avgLoss) : '—')}
          {row('Biggest', most(s().bestTrade), most(s().worstTrade))}
          {row('Average hold', hold(s().avgHoldWin), hold(s().avgHoldLoss))}
        </tbody>
      </table>
    </Box>
  );
}

/** How many groups stand in view before the rest are asked for. */
const GROUPS = 7;

/** Each group on a line: its name, its trades and its share won, its net as a bar against the biggest, and the net. */
function Bars(props: { groups: Group[]; label: (key: string) => string; onOpen: (key: string) => void }) {
  const most = createMemo(() => Math.max(0.01, ...props.groups.map((g) => Math.abs(g.pnl))));
  const [all, setAll] = createSignal(false);
  // One alone is not worth a press to see.
  const more = () => props.groups.length > GROUPS + 1;
  const shown = () => (more() && !all() ? props.groups.slice(0, GROUPS) : props.groups);
  return (
    <>
      <div class="jx-groups" style={{ '--rows': shown().length }}>
        <For each={shown()}>
          {(g) => (
            <button class="jx-group" data-tip="See these trades" onClick={() => props.onOpen(g.key)}>
              <span class="name">{props.label(g.key)}</span>
              <span class="of num">{listed(tlf('{0} · {1}% won', manyTrades(g.trades), g.winRate.toFixed(0)))}</span>
              <span class="jx-track">
                <i class={g.pnl >= 0 ? 'up' : 'down'} style={{ width: `${(Math.abs(g.pnl) / most()) * 100}%` }} />
              </span>
              <span class={`made num ${tone(g.pnl)}`}>{sumText(g.pnl)}</span>
            </button>
          )}
        </For>
      </div>
      <Show when={more()}>
        <button class="jx-link jx-more" aria-expanded={all()} onClick={() => setAll(!all())}>
          <span>{all() ? tl('Less') : tlf('All {0}', props.groups.length)}</span>
        </button>
      </Show>
    </>
  );
}

/** What trading by the plan made beside what slips cost, and each slip's own bill: what filling trades in is for. */
function Slips(props: { trades: Trade[]; onFocus: (f: Focus) => void; onFill: () => void }) {
  const tags = createMemo(() => byTag(props.trades));
  const left = createMemo(() => props.trades.filter(toFill).length);
  const any = () => tags().plan !== null || tags().slipped !== null;
  const side = (label: string, g: Group | null) => (
    <div class="jx-side">
      <span class="jx-cap">{tl(label)}</span>
      <span class={`jx-value num ${g ? tone(g.pnl) : 'dim'}`}>{g ? sumText(g.pnl) : '—'}</span>
      <span class="jx-sub num">{g ? listed(tlf('{0} · {1}% won', manyTrades(g.trades), g.winRate.toFixed(0))) : tl('none yet')}</span>
    </div>
  );
  return (
    <Box
      title="How you traded"
      side={
        <Show when={left() > 0}>
          <button class="jx-link" onClick={() => props.onFill()}>
            <span>{tlf('{0} to fill in', left())}</span>
          </button>
        </Show>
      }
    >
      <Show
        when={any()}
        fallback={<p class="jx-none muted">{tl('Say how each trade was taken as you fill it in. This then shows what trading by the plan makes you, and what each slip, such as FOMO or a moved stop, costs.')}</p>}
      >
        <div class="jx-sides">
          {side('By the plan', tags().plan)}
          {side('With a slip', tags().slipped)}
        </div>
        <Show when={tags().slips.length > 0}>
          <Bars groups={tags().slips} label={(k) => tl(tagLabel(k))} onOpen={(k) => props.onFocus({ by: 'tag', value: k })} />
        </Show>
      </Show>
    </Box>
  );
}

const CARD = new Map(STRATEGY_CARDS.map((c) => [c.id, c.label]));
const BREAKDOWNS = [
  ['strategy', 'Setup'],
  ['pair', 'Pair'],
  ['side', 'Side'],
  ['hold', 'Hold time'],
] as const;

/** Where it was made: closed trades by setup, pair, side, or how long each was held. */
function Breakdown(props: { trades: Trade[]; onFocus: (f: Focus) => void }) {
  const [by, setBy] = createSignal<(typeof BREAKDOWNS)[number][0]>('strategy');
  const label = (k: string) => (by() === 'strategy' ? (k === NO_STRATEGY ? tl('No setup') : CARD.has(k) ? tl(CARD.get(k)!) : k) : tl(k));
  const groups = createMemo(() => {
    const all = groupBy(props.trades, KEYS[by()]);
    // Holds read from the shortest up; the rest, the most made first.
    return by() === 'hold' ? all.filter((g) => holdRank(g.key) >= 0).sort((a, b) => holdRank(a.key) - holdRank(b.key)) : all;
  });
  return (
    <Box title="Where it was made" side={<Pick items={BREAKDOWNS} value={by()} label="By" onChange={setBy} class="by" />}>
      <Bars groups={groups()} label={label} onOpen={(value) => props.onFocus({ by: by(), value })} />
    </Box>
  );
}

/** `$1.2K`, `−$85`: a figure on an axis, short. */
function axisMoney(v: number): string {
  const a = Math.abs(v);
  return `${v < 0 ? '−' : ''}$${a >= 1_000_000 ? `${Number((a / 1_000_000).toFixed(1))}M` : a >= 1000 ? `${Number((a / 1000).toFixed(1))}K` : Number(a.toFixed(2))}`;
}

/** When a curve begins: as its first trade was opened. */
const startOf = (c: ReturnType<typeof equityCurve>): number => Math.min(c[0]!.trade.openedAt ?? c[0]!.trade.startAt, c[0]!.at);

/** The running total of closed trades from nothing, over time, its deepest fall in red; each point read under the pointer or
 *  with the arrow keys. */
function Equity(props: { curve: ReturnType<typeof equityCurve>; fall: { from: number; to: number } | null }) {
  const curve = () => props.curve;
  const shape = createMemo(() => {
    const c = curve();
    const from = startOf(c);
    const to = c[c.length - 1]!.at;
    const [min, max] = [Math.min(0, ...c.map((p) => p.total)), Math.max(0, ...c.map((p) => p.total))];
    const round = niceTicks(min, max);
    const hi = round[round.length - 1]!;
    // No lower than the curve goes, but for a little room: the round figure under it may be far off.
    const lo = min < 0 ? Math.max(round[0]!, min - (hi - min) * 0.05) : 0;
    const ticks = round.filter((v) => v >= lo);
    const y = (v: number) => (hi > lo ? 100 - ((v - lo) / (hi - lo)) * 100 : 50);
    // All in the one minute: evenly, for want of a span.
    const x = (at: number, i: number) => (to > from ? ((at - from) / (to - from)) * 100 : ((i + 1) / c.length) * 100);
    const points = c.map((p, i) => ({ x: x(p.at, i), y: y(p.total) }));
    const line = smoothPath([{ x: 0, y: y(0) }, ...points]);
    const f = props.fall;
    const labels = to - from < 36 * 3_600_000 ? (at: number) => stamp(at).slice(6) : dayMonth;
    return {
      ticks: ticks.map((v) => ({ v, y: y(v) })),
      points,
      line,
      area: `${line}L100,${y(0)}L0,${y(0)}Z`,
      zero: y(0) / 100,
      /** Across, from the high it fell from to its bottom. */
      fall: f && { x: f.from < 0 ? 0 : points[f.from]!.x, to: points[f.to]!.x },
      last: c[c.length - 1]!.total,
      days: [0, 1, 2, 3].map((i) => ({ x: (i / 3) * 100, label: labels(from + ((to - from) * i) / 3) })),
    };
  });
  const [hover, setHover] = createSignal<number | null>(null);
  /** On the red stretch, past the high it begins at. */
  const falling = (i: number) => props.fall !== null && i > props.fall.from && i <= props.fall.to;
  const nearest = (e: PointerEvent & { currentTarget: HTMLElement }) => {
    const r = e.currentTarget.getBoundingClientRect();
    const at = ((e.clientX - r.left) / r.width) * 100;
    let best = 0;
    shape().points.forEach((p, i) => {
      if (Math.abs(p.x - at) < Math.abs(shape().points[best]!.x - at)) best = i;
    });
    setHover(best);
  };
  const keys = (e: KeyboardEvent) => {
    const n = shape().points.length;
    if (e.key === 'ArrowLeft') setHover((h) => Math.max(0, (h ?? n) - 1));
    else if (e.key === 'ArrowRight') setHover((h) => Math.min(n - 1, (h ?? -1) + 1));
    else return;
    e.preventDefault();
  };
  const at = () => {
    const i = hover();
    return i === null ? null : { ...shape().points[i]!, ...curve()[i]! };
  };
  return (
    <div class="jx-eq">
      <div class="jx-eq-plot" tabIndex={0} role="img" aria-label={tlf('Equity: {0}. Arrow keys read each trade.', money(shape().last))} onPointerMove={nearest} onPointerLeave={() => setHover(null)} onBlur={() => setHover(null)} onKeyDown={keys}>
        <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
          <For each={shape().ticks}>{(t) => <line x1="0" x2="100" y1={t.y} y2={t.y} class={t.v === 0 ? 'jx-zero' : 'jx-gridline'} vector-effect="non-scaling-stroke" />}</For>
          {/* Under water it is shaded as the loss it is. */}
          <linearGradient id="jx-water" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1="0" y2="100">
            <stop offset={shape().zero} class="up" />
            <stop offset={shape().zero} class="down" />
          </linearGradient>
          <path d={shape().area} class="jx-area" />
          <path d={shape().line} class="jx-line" vector-effect="non-scaling-stroke" />
          {/* The same curve once more, cut to its deepest fall. */}
          <Show when={shape().fall}>
            {(f) => (
              <>
                <clipPath id="jx-fall">
                  <rect x={f().x} y="-5" width={f().to - f().x} height="110" />
                </clipPath>
                <path d={shape().line} class="jx-line down" clip-path="url(#jx-fall)" vector-effect="non-scaling-stroke" />
              </>
            )}
          </Show>
        </svg>
        <Show when={!at()}>
          <i class="jx-dot" classList={{ down: falling(shape().points.length - 1) }} style={{ left: `${shape().points[shape().points.length - 1]!.x}%`, top: `${shape().points[shape().points.length - 1]!.y}%` }} />
        </Show>
        <Show when={at()}>
          {(p) => (
            <>
              <i class="jx-cross" style={{ left: `${p().x}%` }} />
              <i class="jx-dot" classList={{ down: falling(hover()!) }} style={{ left: `${p().x}%`, top: `${p().y}%` }} />
              <div class="jx-tip num" classList={{ flip: p().x > 60 }} style={{ left: `${p().x}%` }}>
                <b class={tone(p().total)}>{money(p().total)}</b>
                <span class="dim">
                  {dayMonth(p().at)} {stamp(p().at).slice(6)}
                </span>
                <span class="muted">
                  {symbolOf(p().trade.market)} {p().trade.side === 'long' ? tl('Long') : tl('Short')} {money(pnl(p().trade))}
                </span>
                <Show when={p().down > 0}>
                  <span class="bear">{tlf('{0} from the high', money(-p().down))}</span>
                </Show>
              </div>
            </>
          )}
        </Show>
      </div>
      <div class="jx-eq-y num">
        <For each={shape().ticks}>{(t) => <span style={{ top: `${t.y}%` }}>{axisMoney(t.v)}</span>}</For>
      </div>
      <div class="jx-eq-x num">
        <For each={shape().days}>{(d) => <span style={{ left: `${d.x}%` }}>{tl(d.label)}</span>}</For>
      </div>
    </div>
  );
}

const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

const CAL_UNIT_KEY = 'journal-calendar-unit';
type Unit = 'usd' | 'r' | 'pips';
const UNITS: readonly (readonly [Unit, string])[] = [
  ['usd', '$'],
  ['r', 'R'],
];

/** A month of days, each with what its closed trades made and each week's beside it: in money, in R, or in pips where any
 *  of the trades is on a market counted so. */
function Calendar(props: { trades: Trade[]; onDay: (day: string) => void }) {
  const kept = readPref(CAL_UNIT_KEY);
  const [picked, setPicked] = createSignal<Unit>(kept === 'r' || kept === 'pips' ? kept : 'usd');
  const pips = createMemo(() => dailyPips(props.trades));
  const unit = (): Unit => (picked() === 'pips' && pips().size === 0 ? 'usd' : picked());
  const pick = (u: Unit) => {
    setPicked(u);
    writePref(CAL_UNIT_KEY, u);
  };
  /** What a day or a week shows: its money, its R, or its pips; null where nothing in it is counted so, which is not a 0. */
  const measure = (d: { pnl: number; r: number | null; pips: number | null } | undefined): number | null => (!d ? null : unit() === 'r' ? d.r : unit() === 'pips' ? d.pips : d.pnl);
  const figure = (v: number | null, short: boolean) => (v === null ? '—' : unit() === 'r' ? (short ? rText(v).slice(0, -1) : rText(v)) : unit() === 'pips' ? (short ? compact(v) : pipsText(v)) : short ? compact(v) : sumText(v));
  // It opens on the last month anything closed in, not on an empty one.
  const last = new Date(Math.max(0, ...props.trades.filter(isClosed).map(when)) || Date.now());
  const [month, setMonth] = createSignal({ y: last.getFullYear(), m: last.getMonth() });
  const days = createMemo(() => new Map([...dailyPnl(props.trades)].map(([day, d]) => [day, { ...d, pips: pips().get(day) ?? null }])));
  const cells = createMemo(() => {
    const { y, m } = month();
    const first = new Date(y, m, 1);
    const lead = (first.getDay() + 6) % 7;
    const count = new Date(y, m + 1, 0).getDate();
    const days = [...Array<null>(lead).fill(null), ...Array.from({ length: count }, (_, i) => localDay(new Date(y, m, i + 1).getTime()))];
    return [...days, ...Array<null>((7 - (days.length % 7)) % 7).fill(null)];
  });
  const sum = (of: (string | null)[]) =>
    of.reduce(
      (all, day) => {
        const d = day ? days().get(day) : undefined;
        return d ? { pnl: all.pnl + d.pnl, r: plus(all.r, d.r), pips: plus(all.pips, d.pips), trades: all.trades + d.trades } : all;
      },
      { pnl: 0, r: null as number | null, pips: null as number | null, trades: 0 },
    );
  /** Monday to Sunday, a row each: the days of this month in it, and what they made together. */
  const weeks = createMemo(() =>
    Array.from({ length: cells().length / 7 }, (_, i) => {
      const row = cells().slice(i * 7, i * 7 + 7);
      return { row, ...sum(row), first: row.find((day) => day !== null)! };
    }),
  );
  const inMonth = createMemo(() => sum(cells()));
  const total = () => measure(inMonth());
  // The shade is by what is shown: the day that made the most in R need not be the one that made the most money.
  const biggest = createMemo(() => Math.max(unit() === 'r' ? 0.01 : 0.1, ...cells().map((day) => Math.abs((day ? measure(days().get(day)) : null) ?? 0))));
  const step = (n: number) => setMonth(({ y, m }) => ({ y: m + n < 0 ? y - 1 : m + n > 11 ? y + 1 : y, m: (m + n + 12) % 12 }));
  const now = localDay(Date.now());
  return (
    <section class="jb jx-cal">
      <header class="jb-head">
        <h3>{tl('P&L calendar')}</h3>
        <span class="jx-cal-turn">
          <button class="iconbtn" aria-label={tl('Previous month')} onClick={() => step(-1)}>
            <i class="prev">
              <Icon name="chevron" size={11} />
            </i>
          </button>
          <span class="jx-cal-month">{dateText('month', new Date(month().y, month().m, 1))}</span>
          <button class="iconbtn" aria-label={tl('Next month')} onClick={() => step(1)}>
            <i class="next">
              <Icon name="chevron" size={11} />
            </i>
          </button>
        </span>
        <span class={`jx-cal-made num ${tone(total())}`}>{figure(total(), false)}</span>
        <Pick items={pips().size > 0 ? [...UNITS, ['pips', 'Pips'] as const] : UNITS} value={unit()} label="Each day in" onChange={pick} />
      </header>
      <div class="jx-cal-grid">
        <For each={WEEKDAYS}>{(d) => <span class="jx-wd">{tl(d)}</span>}</For>
        <span class="jx-wd wk">{tl('Week')}</span>
        <For each={weeks()}>
          {(week) => (
            <>
              <For each={week.row}>
                {(day) => {
                  const d = () => (day ? days().get(day) : undefined);
                  const v = () => measure(d());
                  const strength = () => Math.min(1, Math.abs(v() ?? 0) / biggest());
                  return (
                    <button
                      class="jx-day"
                      disabled={!d()}
                      onClick={() => props.onDay(day!)}
                      classList={{ blank: !day, up: (v() ?? 0) > 0, down: (v() ?? 0) < 0, today: day === now }}
                      style={{ '--s': String(0.1 + strength() * 0.22) }}
                      data-tip={d() ? tlf('{0}: {1} from {2}', day, money(d()!.pnl), manyTrades(d()!.trades)) : undefined}
                    >
                      <Show when={day}>
                        <span class="jx-date">{Number(day!.slice(8))}</span>
                        <Show when={v() !== null}>
                          <span class={`num ${tone(v())}`}>{figure(v(), true)}</span>
                        </Show>
                      </Show>
                    </button>
                  );
                }}
              </For>
              <span class={`jx-week num ${week.trades > 0 && measure(week) !== null ? tone(measure(week)) : 'dim'}`} data-tip={week.trades > 0 ? tlf('Week of {0}: {1} from {2}', week.first, money(week.pnl), manyTrades(week.trades)) : undefined}>
                <span>{week.trades > 0 ? figure(measure(week), true) : '—'}</span>
              </span>
            </>
          )}
        </For>
      </div>
    </section>
  );
}

/** `+1.2K`, `−85`, `+4.5`: a calendar day's figure, short. */
function compact(v: number): string {
  const a = Math.abs(v);
  if (a < 999.5) return pipsNumber(a < 10 ? Number(v.toFixed(1)) : Math.round(v));
  const [n, unit] = a < 999_500 ? [a / 1000, 'K'] : [a / 1_000_000, 'M'];
  return `${v < 0 ? '−' : '+'}${n < 9.95 ? n.toFixed(1) : Math.round(n)}${unit}`;
}
