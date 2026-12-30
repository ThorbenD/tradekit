// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * A closed trade, or a stretch of them, as a picture to share: seen as it will be,
 * with what stands on it picked under it. Saved or copied, and made in this browser:
 * nothing of it is sent anywhere.
 */
import { createEffect, createMemo, createSignal, For, onCleanup, onMount, Show, type JSX } from 'solid-js';
import { tl, tlf } from '../lib/i18n';
import { Icon } from '../lib/icons';
import { symbolOf, venueLabel } from '../lib/markets';
import { copyPicture, savePicture } from '../lib/save-picture';
import { curveShape } from './Curve';
import { smoothPath } from './curve';
import { setupLabel, SetupSketch } from './FillIn';
import { entryOf, equityCurve, isClosed, money, outcome, rText, stats, when, type Trade } from './model';
import { Chip, held, lev, Pick, type PriceText, tone } from './parts';
import { dateText, say } from './say';
import { drawShare, HIGH, PLOT, WIDE, type Face, type Tone } from './share-draw';
import { figuresOfRun, figuresOfTrade, FIGURES, keepChoice, keptChoice, PARTS, standing, type Figure, type Kind, type Part } from './share-face';
import { shapeOf, spanOf, type Trace } from './trace';
import { watchTrace } from './trace-store';

const FIGURE_LABEL: Record<Figure, string> = { pct: 'Return', won: 'Win rate', r: 'R', money: 'Money' };
const PART_LABEL: Record<Part, string> = { chart: 'Chart', prices: 'Entry and exit', setup: 'Setup', counts: 'Trades' };
const WHOLE = { day: 'numeric', month: 'short', year: 'numeric' } as const;
const dayText = (ms: number) => new Date(ms).toLocaleDateString(document.documentElement.lang === 'en' ? 'en-GB' : document.documentElement.lang || 'en-GB', WHOLE);

function image(src: string): Promise<HTMLImageElement | null> {
  return new Promise((done) => {
    const img = new Image();
    img.onload = () => done(img);
    img.onerror = () => done(null);
    img.src = src;
  });
}

/** `trades` are one trade to share, or all of the stretch `title` names. */
export function ShareCard(props: { trades: Trade[]; title?: string; price: PriceText; onClose: () => void }) {
  let canvas!: HTMLCanvasElement;
  let sketched: HTMLSpanElement | undefined;
  const kind: Kind = props.title === undefined ? 'trade' : 'run';
  const trade = props.trades[0]!;
  const closed = props.trades.filter(isClosed);
  const s = stats(props.trades);
  const has = kind === 'trade' ? figuresOfTrade(trade) : figuresOfRun(s);
  const [choice, setChoice] = createSignal(keptChoice(kind));
  const stand = createMemo(() => standing(kind, choice(), has));
  const there = FIGURES[kind].filter((f) => has[f] !== undefined);
  const parts = PARTS[kind].filter((p) => (p === 'setup' ? !!trade.strategy : p === 'chart' ? kind === 'trade' || closed.length > 1 : true));
  const change = (next: Partial<ReturnType<typeof choice>>) => keepChoice(kind, setChoice({ ...choice(), ...next }));
  const flip = (what: Figure | Part) => change({ show: choice().show.includes(what) ? choice().show.filter((x) => x !== what) : [...choice().show, what] });

  const [owl, setOwl] = createSignal<HTMLImageElement | null>(null);
  const [sketch, setSketch] = createSignal<HTMLImageElement | null>(null);
  const [trace, setTrace] = createSignal<Trace | null>(null);
  onMount(() => {
    void image('/mark.svg').then(setOwl);
    // The setup's own sketch, as the page draws it.
    const svg = sketched?.querySelector('svg[viewBox="0 0 60 36"]')?.cloneNode(true) as SVGElement | undefined;
    if (svg) {
      for (const [k, v] of [['xmlns', 'http://www.w3.org/2000/svg'], ['width', '180'], ['height', '108'], ['color', getComputedStyle(sketched!).color]] as const) svg.setAttribute(k, v);
      void image(`data:image/svg+xml,${encodeURIComponent(svg.outerHTML)}`).then(setSketch);
    }
    if (kind === 'trade') onCleanup(watchTrace(trade, Date.now(), setTrace));
  });

  const figure = (f: Figure): { text: string; tone: Tone } => {
    const v = has[f]!;
    const text = f === 'money' ? money(v) : f === 'r' ? rText(v) : f === 'won' ? `${v.toFixed(0)}%` : `${v > 0 ? '+' : v < 0 ? '−' : ''}${Math.abs(v).toFixed(1)}%`;
    if (f === 'won') return { text: stand().big === 'won' ? text : tlf('{0} won', text), tone: 'text' };
    return { text, tone: kind === 'trade' && outcome(trade) === 'even' ? 'even' : ((tone(v) || 'text') as Tone) };
  };
  const face = createMemo((): Face => {
    const on = (p: Part) => parts.includes(p) && choice().show.includes(p);
    const { big, small } = stand();
    const said = { big: big ? figure(big) : { text: '—', tone: 'muted' as Tone }, small: small.map(figure) };
    if (kind === 'run') {
      const all = equityCurve(closed);
      const shape = curveShape(all.map((p) => p.total));
      const [zero, points] = [(shape.y(0) * PLOT.h) / 100, shape.points.map((p) => ({ x: (p.x * PLOT.w) / 100, y: (p.y * PLOT.h) / 100 }))];
      const [from, to] = [Math.min(...closed.map(when)), Math.max(...closed.map(when))];
      const plain: [string, string][] = [[tl('Trades'), String(s.closed)]];
      if (big !== 'won' && !small.includes('won')) plain.push([tl('Win rate'), `${s.winRate.toFixed(0)}%`]);
      if (s.profitFactor !== null) plain.push([tl('Made per $1 lost'), `$${s.profitFactor.toFixed(2)}`]);
      return {
        ...said,
        title: props.title!,
        beside: big === 'won' ? tl('Win rate') : '',
        when: from === to ? dayText(to) : `${dateText('short', new Date(from))} – ${dayText(to)}`,
        facts: on('counts') ? plain : [],
        setup: null,
        chart: on('chart') && points.length > 0 ? { kind: 'run', line: smoothPath([{ x: 0, y: zero }, ...points]), zero, end: points[points.length - 1]! } : null,
      };
    }
    const span = spanOf(trade, Date.now());
    const heldMs = trade.openedAt !== null && trade.closedAt !== null ? trade.closedAt - trade.openedAt : null;
    const o = outcome(trade);
    return {
      ...said,
      title: symbolOf(trade.market),
      box: { text: trade.side === 'long' ? tl('Long') : tl('Short'), tone: trade.side === 'long' ? 'bull' : 'bear' },
      beside: `${lev(trade.leverage)}  ${venueLabel(trade.market)}`,
      when: dayText(when(trade)),
      facts: on('prices') ? [[tl('Entry'), props.price(trade.market, entryOf(trade))], [tl('Exit'), props.price(trade.market, trade.exit)], ...(heldMs !== null ? [[say('Held'), held(heldMs)] as [string, string]] : [])] : [],
      setup: on('setup') ? { name: setupLabel(trade.strategy), sketch: sketch() } : null,
      chart: on('chart') && span ? { kind: 'trade', shape: shapeOf(trade, trace(), span, PLOT.w, PLOT.h), bare: trace() === null, tone: o === 'win' ? 'bull' : o === 'loss' ? 'bear' : 'even' } : null,
    };
  });
  // Its file is made as it is drawn, so it is in hand at the press: a phone's share sheet and the clipboard are only given then.
  let file!: Promise<Blob | null>;
  createEffect(() => {
    drawShare(canvas, face(), owl());
    file = new Promise((done) => canvas.toBlob(done, 'image/png'));
  });
  const save = async () => {
    const b = await file;
    if (b) savePicture(b, `tradoor ${kind === 'trade' ? `${symbolOf(trade.market)} ${trade.side}` : props.title} ${new Date(when(trade)).toISOString().slice(0, 10)}.png`);
  };
  const row = (name: string, children: JSX.Element) => (
    <div>
      <span>{tl(name)}</span>
      {children}
    </div>
  );
  return (
    <div class="backdrop" onPointerDown={() => props.onClose()}>
      <div class="dialog jy-share" role="dialog" aria-modal="true" aria-label={tl('Share as a picture')} onPointerDown={(e) => e.stopPropagation()}>
        <header>
          <h2>
            <span>{tl('Share as a picture')}</span>
          </h2>
          <button class="iconbtn" aria-label={tl('Close')} onClick={() => props.onClose()}>
            <Icon name="close" size={15} />
          </button>
        </header>
        <canvas ref={canvas} width={WIDE} height={HIGH} role="img" aria-label={`${face().title} ${face().big.text}`} />
        <div class="picks">
          <Show when={there.length > 1}>{row('Large figure', <Pick items={there.map((f) => [f, FIGURE_LABEL[f]] as const)} value={stand().big ?? there[0]!} label="Large figure" onChange={(big) => change({ big })} />)}</Show>
          {row(
            'Also on it',
            <span class="also">
              <For each={there.filter((f) => f !== stand().big)}>{(f) => <Chip on={choice().show.includes(f)} label={FIGURE_LABEL[f]} onClick={() => flip(f)} />}</For>
              <For each={parts}>{(p) => <Chip on={choice().show.includes(p)} label={PART_LABEL[p]} onClick={() => flip(p)} />}</For>
            </span>,
          )}
        </div>
        <footer>
          <button class="jx-btn" onClick={() => copyPicture(file)}>
            <Icon name="copy" size={12} />
            <span>{tl('Copy')}</span>
          </button>
          <button class="jx-go" onClick={() => void save()}>
            <span>{tl('Save PNG')}</span>
          </button>
        </footer>
        <span hidden class="sketch" ref={sketched}>
          <Show when={trade.strategy}>
            <SetupSketch of={trade.strategy} />
          </Show>
        </span>
      </div>
    </div>
  );
}
