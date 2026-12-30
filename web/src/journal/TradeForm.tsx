// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * A trade added by hand, or one changed: the same form for both. An entry and a
 * size are all it needs. No exit leaves it open; a stop and a target let price
 * follow it; in at more prices than one, or out in parts, is a tap on each
 * (`StepBox.tsx`), its average and what it makes reckoned as they are typed.
 */
import { batch, createMemo, createSignal, type JSX, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import { setDrawingsChanged } from '../app/ui';
import { SymbolSearch } from '../components/SymbolSearch';
import { errorText } from '../lib/api';
import { rememberSize } from '../lib/drawing-options';
import { defaultStyle } from '../lib/drawing-style';
import { VenueTag } from '../lib/exchanges';
import { tl, tlf } from '../lib/i18n';
import { Icon } from '../lib/icons';
import { symbolOf } from '../lib/markets';
import { readPref, writePref } from '../lib/prefs';
import { marketOf, targetChart } from '../workspace/store';
import { cents, marginFor } from './legs';
import { book, isClosed, journalApi, localInput, money, pnl, rText, tracked, typed, type Leg, type Side as Way, type Trade, type TradePatch } from './model';
import { coinOf, Field, fromEntry, Mini, Pick, pipsText, type PriceText, ShareSlider, Side, sizeText, tone } from './parts';
import { pipsBetween } from './pips';
import { say } from './say';
import { StepBox, type StepHint } from './StepBox';
import { coinsOf, fillsOf, inUnit, isNone, levelsOf, priceOf, sharesOf, slid, step, stepsOf, stepsProblem, timeOf, whole, type In, type Step, type Unit } from './steps';

const UNIT_KEY = 'journal-size-unit';
export const sizeUnit = (): Unit => (readPref(UNIT_KEY) === 'coins' ? 'coins' : 'margin');
export const keepUnit = (u: Unit): void => writePref(UNIT_KEY, u);
const SIDES = [
  ['long', 'Long'],
  ['short', 'Short'],
] as const;

/** Who says how a trade went: price, or its owner, step by step; or it was evened, or never taken. */
type Mode = 'auto' | 'hand' | 'breakeven' | 'cancelled';
const modeOf = (t: Trade): Mode => (t.auto ? 'auto' : t.status === 'breakeven' || t.status === 'cancelled' ? t.status : 'hand');
const MODE_HINT: Record<Mode, string> = {
  auto: 'Price opens it at the entry and closes it at the stop or the target.',
  hand: 'You say where it went in and out.',
  breakeven: 'Out at the entry: no gain, no loss.',
  cancelled: 'Left out of every figure.',
};

export function TradeForm(props: { trade?: Trade; price: PriceText; digits: (market: string, v: number) => number; onClose: () => void; onDone: (t: Trade) => void }) {
  const was = props.trade;
  const chart = targetChart();
  const [market, setMarket] = createSignal(was?.market ?? (chart ? marketOf(chart) : 'binance-perp:BTCUSDT'));
  const [picking, setPicking] = createSignal(false);
  const [side, setSide] = createSignal<Way>(was?.side ?? 'long');
  const [unit, setUnit] = createSignal<Unit>(sizeUnit());
  const [mode, setMode] = createSignal<Mode>(was ? modeOf(was) : 'hand');
  // As the last position was sized, or the factory's.
  const last = defaultStyle('long');
  // A price to the market's decimals, as its chart quotes it: not the float's tail an average leaves.
  const plain = (v: number) => String(Number(v.toFixed(props.digits(market(), v))));
  const read = (done: boolean) => stepsOf(was!, { done, unit: unit(), plain, clock: localInput });
  const start = was ? read(mode() !== 'auto') : { ins: [step('', unit() === 'margin' ? String(Number(last.margin) || 100) : '')], outs: [step()], stops: [step()], targets: [step()] };
  const [ins, setIns] = createSignal<Step[]>(start.ins);
  const [outs, setOuts] = createSignal<Step[]>(start.outs);
  const [stops, setStops] = createSignal<Step[]>(start.stops);
  const [targets, setTargets] = createSignal<Step[]>(start.targets);
  const [leverage, setLeverage] = createSignal(String(was ? (was.leverage > 0 ? was.leverage : 1) : Number(last.leverage) || 1));
  const [fees, setFees] = createSignal(was?.fees ? String(was.fees) : '');
  const first = { opened: was?.openedAt ?? was?.startAt ?? Date.now(), closed: was?.closedAt ?? Date.now() };
  const [openedAt, setOpenedAt] = createSignal(localInput(first.opened));
  const [closedAt, setClosedAt] = createSignal(localInput(first.closed));
  const [times, setTimes] = createSignal([...start.ins, ...start.outs].some((s) => s.at !== ''));
  const [error, setError] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  /** Typed in: a press beside it does not throw that away. */
  const [touched, setTouched] = createSignal(false);

  const dir = () => (side() === 'long' ? 1 : -1);
  const lever = () => (typed(leverage()) > 0 ? typed(leverage()) : 1);
  /** A time left as it was filled in is still the moment it was, not the minute it reads. */
  const opened = () => (openedAt() === localInput(first.opened) ? first.opened : Date.parse(openedAt()));
  const closed = () => (closedAt() === localInput(first.closed) ? first.closed : Date.parse(closedAt()));
  const fee = () => (fees().trim() === '' ? 0 : typed(fees()));

  const entry = () => priceOf(ins()[0]!);
  const went = createMemo((): In[] => ins().map((s, i) => ({ price: priceOf(s), coins: coinsOf(s, unit(), lever()), at: i === 0 ? opened() : timeOf(s, opened()) })));
  const all = createMemo(() => whole(went()));
  const times1 = () => all().coins / went()[0]!.coins;
  const stop = createMemo(() => levelsOf(stops(), 'cut', entry(), times1()));
  const target = createMemo(() => levelsOf(targets(), 'take', entry(), times1()));
  /** Price follows a trade with a stop and a target nobody has said more of, on a market it is read on. */
  const followed = () => (was ? mode() === 'auto' : isNone(outs()) && stop().end !== null && target().end !== null && tracked(market()));
  const told = createMemo(() => fillsOf(went(), outs(), side() === 'long', closed()));
  /** The same in the order it happened: what each part out made is against what was held as it went. */
  const inOrder = createMemo(() => [...told()].sort((a, b) => a.at - b.at));
  const so = createMemo(() => book({ side: side(), fills: inOrder() }));
  const out = createMemo(() => (isNone(outs()) ? 0 : sharesOf(outs()).reduce((a, b) => a + b, 0)));
  const done = () => out() > 99.99;
  /** What steps out at these prices make against the average, all that is to go in being in. */
  const makes = (steps: Step[]) => sharesOf(steps).map((share, i) => (priceOf(steps[i]!) - all().average) * dir() * all().coins * (share / 100));
  const sum = (xs: number[]) => xs.reduce((a, b) => a + b, 0);
  const risk = () => (isNone(stops()) ? 0 : Math.max(0, -sum(makes(stops()))));
  const reward = () => (isNone(targets()) ? 0 : sum(makes(targets())));

  /** The same sizes, in the other unit. */
  const measure = (u: Unit) => {
    batch(() => {
      setIns(inUnit(ins(), unit(), u, lever()));
      setUnit(u);
    });
    keepUnit(u);
  };
  /** Its plan where price decides, what was filled where the hand does: whichever it is, as the trade has it. */
  const decide = (m: Mode) => {
    if (!was) return;
    if ((m === 'auto') !== (mode() === 'auto')) {
      const s = read(m !== 'auto');
      batch(() => {
        setIns(s.ins);
        setOuts(s.outs);
      });
    }
    setMode(m);
  };

  const problem = createMemo((): string | null => {
    const more = ins().length > 1;
    if (went().some((x) => !(x.price > 0))) return more ? tl('Give every entry a price, or take it out.') : tl('Give it an entry price.');
    if (went().some((x) => !(x.coins > 0))) return more ? tl('Give every entry a size.') : tl('Give it a size.');
    if (!(typed(leverage()) > 0)) return tl('Leverage is an amount above 0.');
    for (const [title, steps, shown] of [['Exit', outs(), mode() === 'hand'], ['Stop loss', stops(), true], ['Take profit', targets(), true]] as const) {
      const wrong = shown ? stepsProblem(steps) : null;
      if (wrong) return `${say(title)}: ${tl(wrong)}`;
    }
    const past = (steps: Step[], way: number) => !isNone(steps) && steps.some((s) => !((priceOf(s) - entry()) * way * dir() > 0));
    if (past(stops(), -1)) return side() === 'long' ? tl('A long’s stop goes below its entry.') : tl('A short’s stop goes above its entry.');
    if (past(targets(), 1)) return side() === 'long' ? tl('A long’s target goes above its entry.') : tl('A short’s target goes below its entry.');
    const [low, high] = [stop().end, target().end];
    if ((mode() === 'auto' || (was && was.drawingId !== null)) && (low === null || high === null)) return tl('Price needs both a stop and a target to follow a trade by.');
    if (followed() && went().slice(1).some((x) => x.price === entry() || x.price <= Math.min(low!, high!) || x.price >= Math.max(low!, high!))) return tl('Another entry goes between the stop and the target, at a price of its own.');
    if (Number.isNaN(fee())) return tl('Fees are an amount, or nothing.');
    if (Number.isNaN(opened()) || (out() > 0 && Number.isNaN(closed()))) return tl('Give it a date and a time.');
    if (mode() === 'hand' && told().some((f, i) => Number.isNaN(f.at) || (i > 0 && f.at < opened())) ) return tl('Give every step a time.');
    if (mode() !== 'auto' && (out() > 0 || mode() !== 'hand') && closed() < opened()) return tl('It cannot close before it opened.');
    return null;
  });

  const legs = (): Leg[] => [...stop().legs, ...target().legs];
  /** What the form says, as the server takes it. */
  const payload = createMemo((): TradePatch => {
    if (problem() !== null) return {};
    const plan = { stop: stop().end ?? entry(), target: target().end ?? entry(), leverage: lever(), fees: fee() };
    if (mode() === 'cancelled') return { status: 'cancelled', closedAt: closed() };
    if (mode() === 'breakeven') return { ...plan, entry: entry(), qty: went()[0]!.coins, legs: legs(), status: 'breakeven', closedAt: closed() };
    if (followed()) return { ...plan, entry: entry(), qty: went()[0]!.coins, legs: [...legs(), ...went().slice(1).map((x): Leg => ({ kind: 'add', price: x.price, share: x.coins / went()[0]!.coins }))], ...(was ? { auto: true } : {}) };
    return { ...plan, legs: legs(), fills: told() };
  });
  const base = was ? { mode: mode(), now: payload() } : null;
  /** What is to be sent of a change: only what is not as it was. */
  const change = createMemo((): TradePatch => {
    const now = payload() as Record<string, unknown>;
    if (!base) return now;
    // Another way of deciding it is all of it again.
    if (base.mode !== mode()) return now;
    const before = base.now as Record<string, unknown>;
    return Object.fromEntries(Object.entries(now).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(before[k])));
  });
  const dirty = () => Object.keys(change()).length > 0;

  const submit = async (ev: Event) => {
    ev.preventDefault();
    setError(problem());
    if (problem() !== null) return;
    setBusy(true);
    try {
      if (was) {
        const t = await journalApi.update(was.id, change());
        // Its position on the chart moved, or was resized, with it.
        if (was.drawingId !== null) setDrawingsChanged({ market: was.market });
        props.onDone(t);
      } else {
        rememberSize({ margin: cents(marginFor(went()[0]!.coins, entry(), lever())), leverage: lever() });
        // One not set is left out: the server keeps none at the entry.
        const { stop: s, target: g, status: _, ...rest } = payload();
        props.onDone(await journalApi.create({ ...rest, market: market(), side: side(), entry: entry(), qty: went()[0]!.coins, startAt: opened(), ...(s !== entry() ? { stop: s } : {}), ...(g !== entry() ? { target: g } : {}) }));
      }
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  const made = (steps: Step[], i: number): StepHint | undefined => {
    const v = isNone(steps) || !(priceOf(steps[i]!) > 0) || !(all().coins > 0) ? null : makes(steps)[i]!;
    return v === null ? undefined : { text: money(v), tone: tone(v) };
  };
  const got = (i: number): StepHint | undefined => {
    const f = told()[ins().length + i];
    const v = f && f.price > 0 && f.qty > 0 ? so().made[inOrder().indexOf(f)]! : NaN;
    return Number.isNaN(v) ? undefined : { text: money(v), tone: tone(v) };
  };
  const away = (steps: Step[], i: number): StepHint | undefined => {
    const [price, from, v] = [priceOf(steps[i]!), all().average > 0 ? all().average : entry(), made(steps, i)];
    const pips = pipsBetween(market(), from, price);
    const far = pips === null ? fromEntry(price, from) : pipsText(Math.abs(pips), false);
    return far === undefined ? undefined : { text: v ? `${far} · ${v.text}` : far, tone: v?.tone };
  };
  const worth = (coins: number, price: number) => money(coins * price).replace('+', '');
  const sizeHint = (x: In) => {
    if (!(x.coins > 0)) return ins().length > 1 ? '' : unit() === 'margin' ? tl('What you put up') : tl('How many coins');
    return unit() === 'margin' ? `${sizeText(x.coins)} ${coinOf(market())}` : tlf('Worth {0}', worth(x.coins, x.price));
  };
  const steps = () => ins().length + (mode() === 'hand' ? outs().length : 1) > 2;
  /** What it comes to: made so far, or once price gets there. */
  const result = (): JSX.Element => {
    if (problem() !== null) return <span class="dim">{was ? '' : tl('What it makes shows here')}</span>;
    if (mode() === 'cancelled') return <span class="dim">{tl('Left out of every figure.')}</span>;
    if (mode() === 'breakeven') return <b class="num">{money(-fee())}</b>;
    if (mode() === 'hand' && out() > 0) {
      const v = so().realized - fee();
      return (
        <>
          <b class={`num ${tone(v)}`}>{money(v)}</b>
          <span class="muted num">{done() ? (risk() > 0 ? rText(v / risk()) : '') : tlf('so far, {0}% still held', String(Number((100 - out()).toFixed(1))))}</span>
        </>
      );
    }
    // Decided already, and nothing it was decided by has changed.
    if (was && mode() === 'auto' && isClosed(was) && !dirty()) return <b class={`num ${tone(pnl(was))}`}>{money(pnl(was))}</b>;
    return (
      <span class="tf-plan">
        <Show when={risk() > 0 || reward() > 0}>
          <span class="num">
            <Show when={risk() > 0}>
              <span class="bear">{money(-risk())}</span> <span class="dim">{tl('at the stop')}</span>{' '}
            </Show>
            <Show when={reward() > 0}>
              <span class="bull">{money(reward())}</span> <span class="dim">{tl('at the target')}</span>
            </Show>
            <Show when={risk() > 0 && reward() > 0}> <span class="muted">{(reward() / risk()).toFixed(2)}R</span></Show>
          </span>
        </Show>
        <span class="dim">{followed() ? tl('Price opens and closes it.') : tl('Open until you close it.')}</span>
      </span>
    );
  };
  const modes = (): [Mode, string][] => [
    ...(was && (was.tracked || was.auto) ? [['auto', 'Price decides'] as [Mode, string]] : []),
    ['hand', 'By hand'],
    ['breakeven', 'Break-even'],
    ['cancelled', 'Never taken'],
  ];
  const levels = (title: string, tip: string, kind: 'bull' | 'bear', list: () => Step[], set: (s: Step[]) => void) => (
    <StepBox title={title} by="share" rest more="Partial" tip={tip} steps={list()} onSteps={set} blank="None" tone={kind} hint={(i) => away(list(), i)} />
  );
  return (
    <div class="backdrop" onClick={(ev) => ev.target === ev.currentTarget && !touched() && props.onClose()}>
      <form class="dialog tf" onSubmit={submit} onInput={() => setTouched(true)} noValidate>
        <header class="jr-head">
          <span class="jr-title">{was ? tl('Change the trade') : tl('Add a trade')}</span>
          <span class="grow" />
          <button type="button" class="iconbtn" aria-label={tl('Close')} onClick={() => props.onClose()}>
            <Icon name="close" size={14} />
          </button>
        </header>
        <div class="tf-body">
          <div class="tf-where">
            <Show
              when={!was}
              fallback={
                <>
                  <Side side={side()} />
                  <b>{symbolOf(market())}</b>
                  <VenueTag market={market()} name />
                </>
              }
            >
              <button type="button" class="jr-in tf-market" aria-label={tlf('Market: {0}', symbolOf(market()))} data-tip="Search every market" onClick={() => setPicking(true)}>
                <span class="sym">{symbolOf(market())}</span>
                <VenueTag market={market()} name />
                <span class="grow" />
                <Icon name="search" size={12} />
              </button>
              <Pick items={SIDES} value={side()} label="Side" onChange={setSide} class="ways" />
            </Show>
          </div>
          <Show when={picking()}>
            {/* In a portal: closing the search on a press outside must not land that click on this dialog's backdrop. */}
            <Portal>
              <SymbolSearch
                initial=""
                title={say('Market')}
                current={market()}
                onClose={() => setPicking(false)}
                onSelect={(m) => {
                  setMarket(m);
                  setPicking(false);
                }}
              />
            </Portal>
          </Show>
          <Show when={was}>
            <div class="tf-mode">
              <Pick items={modes()} value={mode()} label="Outcome" onChange={decide} class="wrap" />
              <p class="jd-hint dim">{mode() === 'auto' && !tracked(market()) ? tl('This market’s prices are not read here: say by hand how it went.') : tl(MODE_HINT[mode()])}</p>
            </div>
          </Show>
          <Show when={mode() !== 'cancelled'}>
            <StepBox
              title="Entry"
              by="size"
              more="Entry"
              tip="In again at another price: the average is worked out for you"
              steps={ins()}
              onSteps={setIns}
              times={times() && !followed()}
              focus={!was}
              hint={(i) => (ins().length > 1 && went()[i]!.coins > 0 && went()[i]!.price > 0 ? { text: sizeHint(went()[i]!) } : undefined)}
              head={
                <Show when={ins().length > 1}>
                  <Pick items={[['margin', 'Margin $'], ['coins', coinOf(market())]] as const} value={unit()} label="Size in" onChange={measure} class="units" />
                </Show>
              }
              foot={
                <>
                  <span class="num" aria-live="polite">
                    <span class="dim">{tl('Average')}</span> <b>{all().coins > 0 && all().average > 0 ? props.price(market(), all().average) : '—'}</b>{' '}
                    <Show when={all().coins > 0}>
                      <span class="muted">
                        {sizeText(all().coins)} {coinOf(market())}, {worth(all().coins, all().average)}
                      </span>
                    </Show>
                  </span>
                  <Mini label="Leverage" value={leverage()} onInput={setLeverage} />
                </>
              }
            >
              <div class="jd-field">
                <span class="jd-label sb-unit">
                  {tl('Size')}
                  <Pick items={[['margin', '$'], ['coins', coinOf(market())]] as const} value={unit()} label="Size in" onChange={measure} class="units" />
                </span>
                <input class="jr-in num" inputmode="decimal" autocomplete="off" aria-label={unit() === 'margin' ? tl('Margin in dollars') : tl('Size in coins')} value={ins()[0]!.size} onInput={(ev) => setIns([{ ...ins()[0]!, size: ev.currentTarget.value }])} onFocus={(ev) => ev.currentTarget.select()} />
                <span class="jd-hint num dim">{sizeHint(went()[0]!)}</span>
              </div>
              <Field label="Leverage" value={leverage()} onInput={setLeverage} />
            </StepBox>
          </Show>
          <Show when={mode() === 'hand'}>
            <StepBox
              title="Exit"
              by="share"
              more="Partial"
              tip="Out in parts: another price, for its share of the position"
              steps={outs()}
              onSteps={setOuts}
              blank="Open"
              times={times()}
              hint={(i) => got(i)}
              foot={
                <>
                  <span class={done() ? 'dim' : 'muted'}>{done() ? tl('All of it out') : tlf('{0}% still held', String(Number(Math.max(0, 100 - out()).toFixed(1))))}</span>
                  <Mini label="Fees $" value={fees()} onInput={setFees} />
                </>
              }
            >
              <Field label="How much %" value={outs()[0]!.size} onInput={(v) => setOuts([{ ...outs()[0]!, size: v }])} placeholder="100" under={<ShareSlider pct={sharesOf(outs())[0] ?? 100} label={tl('How much %')} onPct={(v) => setOuts(slid(outs(), 0, v))} />} hint={out() > 0 && !done() ? tlf('{0}% held', String(Number((100 - out()).toFixed(1)))) : undefined} />
              <Field label="Fees $" value={fees()} onInput={setFees} placeholder="0" />
            </StepBox>
          </Show>
          <Show when={mode() !== 'cancelled'}>
            <div class="tf-ends">
              {levels('Stop loss', 'Cut in parts: the furthest stop closes what is left', 'bear', stops, setStops)}
              {levels('Take profit', 'Taken in parts: the furthest target closes what is left', 'bull', targets, setTargets)}
            </div>
          </Show>
          <section class="sb">
            <header class="sb-head">
              <h3>{tl('Time')}</h3>
              <span class="grow" />
              <Show when={steps() && mode() === 'hand' && !followed()}>
                <button type="button" class="sb-more" aria-pressed={times()} data-tip="A time for every entry and every exit" onClick={() => setTimes(!times())}>
                  <Icon name="calendar" size={10} />
                  <span>{times() ? tl('One for all') : tl('Each step')}</span>
                </button>
              </Show>
            </header>
            <div class="tf-times">
              <label class="jd-field">
                <span class="jd-label">{tl('Opened')}</span>
                <input class="jr-in" type="datetime-local" value={openedAt()} disabled={mode() === 'cancelled' || (was !== undefined && mode() !== 'hand')} onInput={(ev) => setOpenedAt(ev.currentTarget.value)} />
              </label>
              <Show when={mode() !== 'auto' && (mode() !== 'hand' || out() > 0)}>
                <label class="jd-field">
                  <span class="jd-label">{mode() === 'cancelled' ? tl('Called off') : say('Closed')}</span>
                  <input class="jr-in" type="datetime-local" value={closedAt()} onInput={(ev) => setClosedAt(ev.currentTarget.value)} />
                </label>
              </Show>
              <Show when={mode() === 'auto' || mode() === 'breakeven'}>
                <Field label="Fees $" value={fees()} onInput={setFees} placeholder="0" />
              </Show>
            </div>
          </section>
        </div>
        <footer class="tf-foot">
          <div class="tf-made">{result()}</div>
          <button class="jx-go" type="submit" disabled={busy() || (was !== undefined && !dirty() && problem() === null)}>
            <span>{busy() ? tl('Saving…') : was ? tl('Save') : tl('Add the trade')}</span>
          </button>
          <Show when={error() ?? (was && touched() ? problem() : null)}>{(err) => <p class="bear jd-error">{tl(err())}</p>}</Show>
        </footer>
      </form>
    </div>
  );
}
