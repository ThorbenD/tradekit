// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * The picture a trade, or a stretch of them, is shared as: 1200 × 630, the size a
 * post shows whole, drawn at twice that so it stays sharp. It looks as the terminal
 * does in the theme in use, with the owl and the name over it and behind the chart.
 */
import type { Shape } from './trace';

export const [WIDE, HIGH] = [1200, 630];
const SHARP = 2;
/** The bars over and under what it tells, and the room at its sides. */
const [HEAD, FOOT, SIDE] = [84, 92, 48];
/** The chart's place, right of the words. */
export const PLOT = { x: 560, y: HEAD + 34, w: WIDE - SIDE - 560, h: HIGH - HEAD - FOOT - 68 };

export type Tone = 'text' | 'muted' | 'bull' | 'bear' | 'even';
/** What the picture says, in words and figures already chosen. */
export interface Face {
  /** The pair, or the stretch of time. */
  title: string;
  box?: { text: string; tone: Tone };
  /** Beside the title: `10×  Gate Perp`. */
  beside: string;
  /** The day it closed, or from when to when. */
  when: string;
  big: { text: string; tone: Tone };
  small: { text: string; tone: Tone }[];
  facts: [string, string][];
  setup: { name: string; sketch: HTMLImageElement | null } | null;
  /** Drawn in a box as large as `PLOT`. */
  chart: { kind: 'trade'; shape: Shape; bare: boolean; tone: Tone } | { kind: 'run'; line: string; zero: number; end: { x: number; y: number } } | null;
}

/** The theme's own colours, as a canvas takes them. */
function inks(): Record<string, string> {
  const probe = document.body.appendChild(document.createElement('i'));
  const of = (name: string) => ((probe.style.color = `var(--${name})`), getComputedStyle(probe).color);
  const all = Object.fromEntries(['bg', 'surface', 'border', 'text', 'muted', 'dim', 'bull', 'bear', 'even', 'primary'].map((n) => [n, of(n)]));
  probe.remove();
  return all;
}

export function drawShare(canvas: HTMLCanvasElement, f: Face, owl: HTMLImageElement | null): void {
  [canvas.width, canvas.height] = [WIDE * SHARP, HIGH * SHARP];
  const c = canvas.getContext('2d');
  if (!c) return;
  const ink = inks();
  const family = getComputedStyle(document.body).fontFamily || 'monospace';
  c.scale(SHARP, SHARP);
  const box = (x: number, y: number, w: number, h: number, color: string, alpha = 1) => ((c.globalAlpha = alpha), (c.fillStyle = color), c.fillRect(x, y, w, h), (c.globalAlpha = 1));
  const type = (size: number, weight = 400) => (c.font = `${weight} ${size}px ${family}`);
  /** Text with the middle of its capitals on `y`; answers how wide it is. */
  const say = (text: string, x: number, y: number, color: string, align: CanvasTextAlign = 'left') => {
    c.textAlign = align;
    c.fillStyle = color;
    c.fillText(text, x, y + c.measureText('H').actualBoundingBoxAscent / 2);
    return c.measureText(text).width;
  };
  /** As large as it fits. */
  const fit = (text: string, size: number, room: number, weight = 400) => {
    type(size, weight);
    const w = c.measureText(text).width;
    if (w > room) type(Math.floor((size * room) / w), weight);
  };
  const owlAt = (x: number, y: number, h: number, alpha: number) => {
    if (!owl) return;
    c.globalAlpha = alpha;
    c.drawImage(owl, x, y, (h * owl.naturalWidth) / owl.naturalHeight, h);
    c.globalAlpha = 1;
  };

  box(0, 0, WIDE, HIGH, ink.bg!);
  box(0, 0, WIDE, HEAD, ink.surface!);
  box(0, HEAD - 1, WIDE, 1, ink.border!);
  box(0, HIGH - FOOT, WIDE, FOOT, ink.surface!);
  box(0, HIGH - FOOT, WIDE, 1, ink.border!);

  // The name, as the top bar has it.
  const mid = HEAD / 2;
  owlAt(SIDE - 4, mid - 22, 44, 1);
  const at = owl ? SIDE + 64 : SIDE;
  type(25, 700);
  c.letterSpacing = '3px';
  const name = say('TRADOOR', at, mid - 9, ink.text!) - 3;
  c.letterSpacing = '0px';
  type(14, 600);
  const under = [...'TERMINAL'];
  const last = c.measureText('L').width;
  c.globalAlpha = 0.75;
  under.forEach((l, i) => say(l, at + (i * (name - last)) / (under.length - 1), mid + 14, ink.text!));
  c.globalAlpha = 1;
  type(20);
  say(f.when, WIDE - SIDE, mid, ink.muted!, 'right');

  // What it is of.
  const room = (f.chart ? PLOT.x - 40 : WIDE - SIDE) - SIDE;
  const lines = f.small.length;
  const size = f.chart ? 104 : 168;
  const step = f.chart ? 48 : 56;
  // All of it in the middle of the height between the bars.
  let y = HEAD + (HIGH - HEAD - FOOT - (34 + 58 + size * 0.7 + (lines > 0 ? 24 + lines * step : 0))) / 2 + 17;
  let x = SIDE;
  if (f.box) {
    type(18);
    const w = c.measureText(f.box.text).width + 28;
    box(x, y - 17, w, 34, ink[f.box.tone]!, 0.2);
    say(f.box.text, x + 14, y, ink[f.box.tone]!);
    x += w + 18;
  }
  const beside = f.chart ? 18 : 22;
  type(beside);
  const more = f.beside ? c.measureText(f.beside).width + 16 : 0;
  // The pair's name first: what is beside it goes under a long one's length.
  fit(f.title, 34, SIDE + room - x - (more < 190 ? more : 0));
  x += say(f.title, x, y, ink.text!) + 16;
  type(beside);
  if (f.beside && x + more - 16 <= SIDE + room) say(f.beside, x, y + 3, ink.muted!);
  y += 17 + 58 + (size * 0.7) / 2;
  fit(f.big.text, size, room);
  say(f.big.text, SIDE - size * 0.03, y, ink[f.big.tone]!);
  y += (size * 0.7) / 2 + 24 + step / 2;
  for (const s of f.small) {
    fit(s.text, f.chart ? 34 : 42, room);
    say(s.text, SIDE, y, ink[s.tone]!);
    y += step;
  }

  // The chart, the owl behind it: cut out of the picture, it still says where it is from.
  const mark = f.chart ? 190 : 330;
  const across = owl ? (mark * owl.naturalWidth) / owl.naturalHeight : 0;
  if (f.chart) owlAt(PLOT.x + (PLOT.w - across) / 2, PLOT.y + (PLOT.h - mark) / 2, mark, 0.09);
  else owlAt(WIDE - SIDE - across, HEAD + (HIGH - HEAD - FOOT - mark) / 2, mark, 0.16);
  if (f.chart) {
    c.save();
    c.translate(PLOT.x, PLOT.y);
    [c.lineJoin, c.lineCap] = ['round', 'round'];
    const stroke = (d: string, color: string, width: number, dash: number[] = [], alpha = 1) => {
      [c.strokeStyle, c.lineWidth, c.globalAlpha] = [color, width, alpha];
      c.setLineDash(dash);
      c.stroke(new Path2D(d));
      c.globalAlpha = 1;
      c.setLineDash([]);
    };
    const dot = (px: number, py: number, r: number, color: string) => {
      c.beginPath();
      c.arc(px, py, r, 0, Math.PI * 2);
      c.fillStyle = color;
      c.fill();
    };
    if (f.chart.kind === 'trade') {
      const { shape: s, tone } = f.chart;
      const color = ink[tone]!;
      c.globalAlpha = 0.16;
      c.fillStyle = color;
      c.fill(new Path2D(s.zone));
      c.globalAlpha = 1;
      stroke(`M${s.entry.x} ${s.entry.y}H${PLOT.w}`, ink.dim!, 2, [1, 9]);
      if (s.stop) stroke(`M${s.stop.from} ${s.stop.y}H${s.stop.to}`, ink.bear!, 2, [9, 9], 0.7);
      stroke(s.before, ink.dim!, 3, [], 0.6);
      stroke(s.after, ink.dim!, 3, [], 0.6);
      stroke(s.held, color, 4, f.chart.bare ? [3, 11] : []);
      s.dots.forEach((d, i) => {
        const r = i === 0 || i === s.dots.length - 1 ? 8 : 6;
        dot(d.x, d.y, r + 4, ink.bg!);
        dot(d.x, d.y, r, ink.text!);
      });
    } else {
      const { line, zero, end } = f.chart;
      // Green over nothing and red under it, each thinned away on its way there.
      for (const [color, from, to] of [[ink.bull!, 0, zero], [ink.bear!, zero, PLOT.h]] as const) {
        c.save();
        c.beginPath();
        c.rect(-20, from === 0 ? -20 : from, PLOT.w + 40, to - from + 20);
        c.clip();
        const shade = c.createLinearGradient(0, from === 0 ? 0 : PLOT.h, 0, zero);
        shade.addColorStop(0, color);
        shade.addColorStop(1, 'transparent');
        c.globalAlpha = 0.26;
        c.fillStyle = shade;
        c.fill(new Path2D(`${line}L${PLOT.w} ${zero}L0 ${zero}Z`));
        c.globalAlpha = 1;
        stroke(line, color, 4);
        c.restore();
      }
      stroke(`M0 ${zero}H${PLOT.w}`, ink.dim!, 2, [1, 9]);
      const color = end.y > zero + 0.5 ? ink.bear! : ink.bull!;
      c.globalAlpha = 0.25;
      dot(end.x, end.y, 16, color);
      c.globalAlpha = 1;
      dot(end.x, end.y, 8, color);
    }
    c.restore();
  }

  // Under it: the facts, and where to find it.
  const foot = HIGH - FOOT / 2;
  x = SIDE;
  if (f.setup) {
    if (f.setup.sketch) (c.drawImage(f.setup.sketch, x, foot - 18, 60, 36), (x += 76));
    type(20);
    x += say(f.setup.name, x, foot, ink.text!) + 44;
  }
  for (const [label, value] of f.facts) {
    type(20);
    const w = c.measureText(value).width;
    type(15);
    const wide = Math.max(w, c.measureText(label).width);
    if (x + wide > WIDE - SIDE - 270) break;
    say(label, x, foot - 14, ink.muted!);
    type(20);
    say(value, x, foot + 13, ink.text!);
    x += wide + 40;
  }
  type(20);
  say('tradoorterminal.com', WIDE - SIDE, foot, ink.text!, 'right');
}
