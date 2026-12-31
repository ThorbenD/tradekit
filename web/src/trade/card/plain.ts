// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** The share card's plain designs: no owl at play and no joke, and they stand still. In the theme's own colours, where those can be seen. */
import { blank, edge, fit, foot, H, head, INK, W, words, type Ctx, type Face, type Ink } from './face';
import { chance, disc } from './owl';

/** How wide the words are where something stands right of them. */
const ROOM = 520;

/** A theme's colour, or tradoor's own where the theme's is too dark for the card's black: `least` from 0, black, to 1, white. */
function lit(color: string, otherwise: string, least: number): string {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(color);
  if (!m) return otherwise;
  const [r, g, b] = m.slice(1).map((v) => (Number.parseInt(v, 16) / 255) ** 2.2) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > least ? color : otherwise;
}
/** The theme's colours as a card shows them. Read by the page, as a worker that draws one has no theme. */
export function themed(): Ink {
  const of = getComputedStyle(document.documentElement);
  const get = (name: string, otherwise: string, least: number) => lit(of.getPropertyValue(name).trim(), otherwise, least);
  return { bull: get('--bull', INK.bull, 0.1), bear: get('--bear', INK.bear, 0.1), text: get('--text', '#e6e8e6', 0.4), muted: get('--muted', '#8a908a', 0.18) };
}
/** `#rrggbb` as see-through as `a`, from 0 to 1. */
const thin = (color: string, a: number): string => color + Math.round(a * 255).toString(16).padStart(2, '0');

function fill(c: Ctx, color: string | CanvasGradient): void {
  c.fillStyle = color;
  c.fillRect(0, 0, W, H);
}
function glow(c: Ctx, color: string, x: number, y: number, r: number, a: number): void {
  const g = c.createRadialGradient(x, y, 20, x, y, r);
  g.addColorStop(0, thin(color, a));
  g.addColorStop(1, thin(color, 0));
  fill(c, g);
}
/** The coin, its side and its leverage, as one line of words: for designs that have no box for the side. */
const sides = (f: Face): string => [f.long ? 'LONG' : 'SHORT', f.leverage].filter(Boolean).join(' ');

// ---------------------------------------------------------------- classic: a faint grid, a glow of the result's colour

export function classic(c: Ctx, f: Face): void {
  const { ink } = f;
  const tone = f.gain ? ink.bull : ink.bear;
  fill(c, '#070907');
  c.strokeStyle = 'rgba(255,255,255,0.035)';
  c.lineWidth = 1;
  c.beginPath();
  for (let x = 0; x <= W; x += 40) (c.moveTo(x + 0.5, 0), c.lineTo(x + 0.5, H));
  for (let y = 0; y <= H; y += 40) (c.moveTo(0, y + 0.5), c.lineTo(W, y + 0.5));
  c.stroke();
  glow(c, tone, W * 0.78, H * 0.45, 520, 0.2);
  edge(c, thin(tone, 0.53));
  words(c, f, ink);
}

// ---------------------------------------------------------------- chart: the price's own way, from the exchange

export function chart(c: Ctx, f: Face): void {
  const { ink } = f;
  const tone = f.gain ? ink.bull : ink.bear;
  fill(c, '#070907');
  glow(c, tone, W * 0.8, H * 0.5, 460, 0.12);
  const [x0, x1, y0, y1] = [648, 1124, 188, 474];
  const way = f.way;
  const at = way?.trace.at ?? [];
  // A position's line runs on to the price it is at now, which moves after the bars were read.
  const now = way && f.last !== null && way.trace.at.length ? f.last : null;
  const all = [f.entry, f.last ?? f.entry, ...(way?.trace.price ?? [])];
  const [lo, hi] = [Math.min(...all), Math.max(...all)];
  const y = (v: number) => (hi > lo ? y1 - ((v - lo) / (hi - lo)) * (y1 - y0) : (y0 + y1) / 2);
  const end = way ? Math.max(at.at(-1) ?? 0, way.closed) : 1;
  const from = at[0] ?? 0;
  const x = (ms: number) => x0 + ((ms - from) / (end - from || 1)) * (x1 - x0);
  const level = y(f.entry);
  c.lineJoin = 'round';
  c.lineCap = 'round';
  if (way && at.length) {
    // A position ends at now's price; a trade closed goes on a little after it, as the market did.
    const points = way.trace.at.map((ms, i) => ({ ms, v: way.trace.price[i]! }));
    const over = points.at(-1)!.ms > way.closed + 60_000;
    if (!over && now !== null) points.push({ ms: end, v: now });
    const inside = points.filter((p) => p.ms >= (way.opened ?? 0) && p.ms <= way.closed);
    const held = [...(way.opened === null ? [] : [{ ms: Math.max(from, way.opened), v: f.entry }]), ...inside, ...(over && f.last !== null ? [{ ms: way.closed, v: f.last }] : [])];
    const trail = (of: typeof points) => of.forEach((p, i) => (i ? c.lineTo(x(p.ms), y(p.v)) : c.moveTo(x(p.ms), y(p.v))));
    const stroke = (of: typeof points, color: string, width: number) => {
      c.beginPath();
      trail(of);
      c.strokeStyle = color;
      c.lineWidth = width;
      c.stroke();
    };
    stroke(points, thin(ink.muted, 0.55), 2.5);
    if (held.length > 1) {
      c.beginPath();
      trail(held);
      c.lineTo(x(held.at(-1)!.ms), level);
      c.lineTo(x(held[0]!.ms), level);
      c.closePath();
      c.fillStyle = thin(tone, 0.16);
      c.fill();
      stroke(held, tone, 4.5);
    }
    if (way.opened !== null) (disc(c, x(held[0]!.ms), level, 9, '#070907'), disc(c, x(held[0]!.ms), level, 6, ink.text));
    const last = held.at(-1);
    if (last) (disc(c, x(last.ms), y(last.v), 18, thin(tone, 0.25)), disc(c, x(last.ms), y(last.v), 8, tone));
  } else if (f.last !== null) {
    // No prices of then: where it went in and where it is, and no way between them made up.
    const to = y(f.last);
    const g = c.createLinearGradient(0, to, 0, level);
    g.addColorStop(0, thin(tone, 0.3));
    g.addColorStop(1, thin(tone, 0));
    c.fillStyle = g;
    c.fillRect(x0, Math.min(level, to), x1 - x0, Math.abs(level - to));
    c.fillStyle = tone;
    c.fillRect(x0, to - 2, x1 - x0, 4);
    disc(c, x1, to, 18, thin(tone, 0.25));
    disc(c, x1, to, 8, tone);
  }
  c.setLineDash([3, 9]);
  c.strokeStyle = thin(ink.text, 0.6);
  c.lineWidth = 2;
  c.beginPath();
  c.moveTo(x0, level);
  c.lineTo(x1, level);
  c.stroke();
  c.setLineDash([]);
  c.font = `400 18px ${f.font}`;
  c.fillStyle = ink.muted;
  if (way) {
    c.textAlign = 'right';
    c.fillText(way.said, W - 64, 594);
  }
  edge(c, thin(tone, 0.35));
  words(c, f, ink, { room: ROOM, foot: 'left' });
}

// ---------------------------------------------------------------- minimal: the figure and nothing else

export function minimal(c: Ctx, f: Face): void {
  const { ink } = f;
  fill(c, '#0b0c0b');
  head(c, f, ink);
  c.textAlign = 'center';
  c.fillStyle = f.gain ? ink.bull : ink.bear;
  const size = fit(c, f.font, 700, 196, f.pct, W - 160);
  c.fillText(f.pct, W / 2, 330 + size * 0.24);
  if (f.money) {
    c.font = `500 36px ${f.font}`;
    c.fillText(f.money, W / 2, 446);
  }
  // The coin and its side as one line, its middle the card's.
  fit(c, f.font, 600, 34, `${f.name}  ${sides(f)}`, W - 160);
  const [name, rest] = [f.name, `  ${sides(f)}`];
  const [a, b] = [c.measureText(name).width, c.measureText(rest).width];
  c.textAlign = 'left';
  c.fillStyle = ink.text;
  c.fillText(name, (W - a - b) / 2, 208);
  c.fillStyle = ink.muted;
  c.fillText(rest, (W - a - b) / 2 + a, 208);
  foot(c, f, ink);
}

// ---------------------------------------------------------------- contour: a map's lines, each coin its own hills

const [STEP, LINES] = [10, 22];
let hills: { of: string; levels: Path2D[] } | undefined;
/** The lines of equal height over a ground made of a few hills, where they stand worked from the coin's name. */
function heights(of: string): Path2D[] {
  if (hills?.of === of) return hills.levels;
  let seed = 7;
  for (const ch of of) seed = (seed * 31 + ch.codePointAt(0)!) % 9973;
  // One in each part of the right side, so that no coin's is bare.
  const tops = Array.from({ length: 12 }, (_, i) => ({
    x: W * (0.42 + 0.16 * (i % 4) + 0.16 * chance(seed + i * 3)),
    y: H * (0.36 * Math.floor(i / 4) - 0.04 + 0.36 * chance(seed + i * 3 + 1)),
    r: 70 + 75 * chance(seed + i * 3 + 2),
    up: i % 3 === 2 ? -0.8 : 0.6 + 0.7 * chance(seed + i * 5),
  }));
  const [n, m] = [W / STEP + 1, Math.ceil(H / STEP) + 1];
  const z = new Float64Array(n * m);
  for (const t of tops) {
    // A hill's height is that along x times that along y.
    const along = (to: number, middle: number) => Float64Array.from({ length: to }, (_, i) => Math.exp(-((i * STEP - middle) ** 2) / (2 * t.r * t.r)));
    const [ex, ey] = [along(n, t.x), along(m, t.y)];
    for (let j = 0; j < m; j++) for (let i = 0; i < n; i++) z[j * n + i]! += t.up * ex[i]! * ey[j]!;
  }
  const [low, high] = [z.reduce((a, b) => Math.min(a, b)), z.reduce((a, b) => Math.max(a, b))];
  const levels = Array.from({ length: LINES }, (_, k) => {
    const at = low + ((k + 0.5) / LINES) * (high - low);
    // Where the level crosses a side of a square, by that side's number, and the crossings it goes on to.
    const point = new Map<number, [number, number]>();
    const links = new Map<number, number[]>();
    for (let j = 0; j < m - 1; j++) {
      for (let i = 0; i < n - 1; i++) {
        // The square's sides, going round it: those crossed are joined two by two.
        const [a0, b0, c0, d0] = [z[j * n + i]!, z[j * n + i + 1]!, z[(j + 1) * n + i + 1]!, z[(j + 1) * n + i]!];
        if (a0 > at === b0 > at && b0 > at === c0 > at && c0 > at === d0 > at) continue;
        const q = [a0, b0, c0, d0];
        const side = [2 * (j * n + i), 2 * (j * n + i + 1) + 1, 2 * ((j + 1) * n + i), 2 * (j * n + i) + 1];
        const cut: number[] = [];
        for (let s = 0; s < 4; s++) {
          const [a, b] = [q[s]!, q[(s + 1) % 4]!];
          if (a > at === b > at) continue;
          const k2 = (at - a) / (b - a);
          point.set(side[s]!, [(i + [k2, 1, 1 - k2, 0][s]!) * STEP, (j + [0, k2, 1, 1 - k2][s]!) * STEP]);
          cut.push(side[s]!);
        }
        for (let s = 0; s + 1 < cut.length; s += 2) {
          for (const [a, b] of [[cut[s]!, cut[s + 1]!], [cut[s + 1]!, cut[s]!]] as const) links.set(a, [...(links.get(a) ?? []), b]);
        }
      }
    }
    // Each line as one, from end to end or round: thousands of strokes of their own take a tenth of a second to draw.
    const path = new Path2D();
    const walk = (from: number) => {
      path.moveTo(...point.get(from)!);
      for (let id = from, to = links.get(id)!.pop(); to !== undefined; id = to, to = links.get(id)!.pop()) {
        const back = links.get(to)!;
        back.splice(back.indexOf(id), 1);
        path.lineTo(...point.get(to)!);
      }
    };
    for (const [id, to] of links) if (to.length === 1) walk(id);
    for (const [id, to] of links) if (to.length) walk(id);
    return path;
  });
  hills = { of, levels };
  return levels;
}

/** What contour draws under its words, kept: the words change every second, and this takes longer to draw than a frame lasts. */
let kept: { of: string; is: CanvasImageSource } | undefined;
export const forget = (): void => void (kept = undefined);

export function contour(c: Ctx, f: Face): void {
  const { ink } = f;
  const tone = f.gain ? ink.bull : ink.bear;
  const k = c.getTransform().a;
  const of = [f.name, tone, k].join();
  if (kept?.of !== of) {
    const sheet = blank(Math.ceil(W * k), Math.ceil(H * k));
    sheet.setTransform(k, 0, 0, k, 0, 0);
    land(sheet, f.name, tone);
    kept = { of, is: sheet.canvas };
  }
  c.drawImage(kept.is, 0, 0, Math.ceil(W * k) / k, Math.ceil(H * k) / k);
  words(c, f, ink);
}
function land(c: Ctx, name: string, tone: string): void {
  fill(c, '#080b09');
  glow(c, tone, W * 0.84, H * 0.4, 560, 0.16);
  c.lineJoin = 'round';
  heights(name).forEach((path, i) => {
    c.strokeStyle = thin(tone, i % 4 === 0 ? 0.75 : 0.34);
    c.lineWidth = i % 4 === 0 ? 2.2 : 1.3;
    c.stroke(path);
  });
  // Thinning out under the words.
  const g = c.createLinearGradient(0, 0, W, 0);
  g.addColorStop(0, '#080b09');
  g.addColorStop(0.36, '#080b09f2');
  g.addColorStop(0.62, '#080b0999');
  g.addColorStop(0.85, '#080b0900');
  fill(c, g);
  for (const [from, to] of [[0, 150], [H, H - 130]] as const) {
    const v = c.createLinearGradient(0, from, 0, to);
    v.addColorStop(0, '#080b09e6');
    v.addColorStop(1, '#080b0900');
    fill(c, v);
  }
}

// ---------------------------------------------------------------- banknote: the fine turned lines of paper money

let turned: { rose: Path2D[]; border: Path2D } | undefined;
function engraving(): { rose: Path2D[]; border: Path2D } {
  if (turned) return turned;
  const TAU = Math.PI * 2;
  /** One ring of lines: `lines` of them, each the one before turned a little. */
  const ring = (inner: number, outer: number, waves: number, lines: number) => {
    const p = new Path2D();
    for (let k = 0; k < lines; k++) {
      for (let i = 0; i <= 480; i++) {
        const a = (i / 480) * TAU;
        const r = (inner + outer) / 2 + ((outer - inner) / 2) * Math.sin(waves * a + (k / lines) * TAU);
        p[i ? 'lineTo' : 'moveTo'](Math.cos(a) * r, Math.sin(a) * r);
      }
      p.closePath();
    }
    return p;
  };
  const border = new Path2D();
  const [x0, y0, x1, y1] = [15, 15, W - 15, H - 15];
  for (let k = 0; k < 3; k++) {
    const off = (v: number) => 6 * Math.sin((v / 30) * TAU + (k / 3) * TAU);
    for (const y of [y0, y1]) for (let x = x0; x <= x1; x += 3) border[x === x0 ? 'moveTo' : 'lineTo'](x, y + off(x - x0));
    for (const x of [x0, x1]) for (let y = y0; y <= y1; y += 3) border[y === y0 ? 'moveTo' : 'lineTo'](x + off(y - y0), y);
  }
  turned = { rose: [ring(150, 232, 12, 14), ring(96, 176, 9, 12), ring(70, 104, 18, 8)], border };
  return turned;
}

export function banknote(c: Ctx, f: Face): void {
  const { ink } = f;
  const tone = f.gain ? ink.bull : ink.bear;
  const g = c.createLinearGradient(0, 0, W, H);
  g.addColorStop(0, f.gain ? '#07100b' : '#12080a');
  g.addColorStop(1, f.gain ? '#0d2015' : '#260d12');
  fill(c, g);
  const { rose, border } = engraving();
  c.lineWidth = 1;
  c.strokeStyle = thin(tone, 0.32);
  c.stroke(border);
  c.save();
  c.translate(886, 326);
  rose.forEach((p, i) => {
    c.strokeStyle = thin(tone, [0.34, 0.5, 0.7][i]!);
    c.stroke(p);
  });
  disc(c, 0, 0, 66, f.gain ? '#0a1810' : '#1c0b0e');
  c.strokeStyle = tone;
  c.lineWidth = 2;
  c.beginPath();
  c.arc(0, 0, 66, 0, Math.PI * 2);
  c.stroke();
  const coin = f.name.replace(/-PERP$/, '');
  c.textAlign = 'center';
  c.fillStyle = tone;
  const size = fit(c, f.font, 700, 44, coin, 104);
  c.fillText(coin, 0, size * 0.35);
  c.restore();
  words(c, f, ink, { room: ROOM, foot: 'left', note: false });
}

// ---------------------------------------------------------------- statement: a light sheet, its figures in rows

export function statement(c: Ctx, f: Face): void {
  const [text, muted, rule] = ['#171a17', '#6d7069', '#d3d0c5'];
  const tone = f.gain ? '#13713f' : '#b4232c';
  fill(c, '#f5f3ec');
  head(c, f, { bull: text, text, muted }, { note: false });
  c.fillStyle = text;
  c.fillRect(64, 140, W - 128, 4);
  fit(c, f.font, 700, 44, f.name, 560);
  c.fillText(f.name, 64, 226);
  c.fillStyle = tone;
  fit(c, f.font, 700, 136, f.pct, 580);
  c.fillText(f.pct, 58, 384);
  if (f.money) {
    fit(c, f.font, 600, 40, f.money, 560);
    c.fillText(f.money, 64, 450);
  }
  const rows: [string, string][] = [['Side', f.long ? 'Long' : 'Short'], ...(f.leverage ? [['Leverage', f.leverage] as [string, string]] : []), ...(f.prices ?? []), ['Date', f.day]];
  const [x0, x1, each] = [716, W - 64, 68];
  rows.forEach(([name, value], i) => {
    const y = 206 + i * each;
    c.textAlign = 'left';
    c.font = `400 22px ${f.font}`;
    c.fillStyle = muted;
    c.fillText(name, x0, y);
    c.textAlign = 'right';
    c.fillStyle = name === 'Side' ? (f.long ? '#13713f' : '#b4232c') : text;
    c.font = `600 26px ${f.font}`;
    c.fillText(value, x1, y);
    c.fillStyle = rule;
    c.fillRect(x0, y + 22, x1 - x0, 1.5);
  });
  c.textAlign = 'left';
  c.fillStyle = muted;
  c.font = `400 20px ${f.font}`;
  c.fillText(f.venue === 'paper' ? "tradoorterminal.com · Paper trade at Binance's prices" : 'tradoorterminal.com', 64, 566);
}

// ---------------------------------------------------------------- poster: all of it in the result's colour

export function poster(c: Ctx, f: Face): void {
  const { ink } = f;
  const tone = f.gain ? lit(ink.bull, INK.bull, 0.3) : lit(ink.bear, INK.bear, 0.2);
  const black = '#070907';
  fill(c, tone);
  // Along the top as the terminal has it: its own bar, dark.
  c.fillStyle = black;
  c.fillRect(0, 0, W, 136);
  // The coin again, larger than the card.
  const coin = f.name.replace(/-PERP$/, '');
  c.textAlign = 'right';
  c.fillStyle = thin(black, 0.07);
  c.font = `700 480px ${f.font}`;
  c.fillText(coin, W + 30, H - 40);
  head(c, f, { ...ink, bull: tone, muted: '#a3aca6' }, { note: false });
  c.fillStyle = black;
  fit(c, f.font, 700, 224, f.pct, W - 120);
  c.fillText(f.pct, 54, 412);
  const size = fit(c, f.font, 700, 52, f.name, 700);
  c.fillText(f.name, 64, 214);
  const x = 64 + c.measureText(f.name).width + 24;
  const mid = 214 - size * 0.32;
  c.font = `700 26px ${f.font}`;
  const wide = c.measureText(sides(f)).width + 32;
  c.fillRect(x, mid - 23, wide, 46);
  c.fillStyle = tone;
  c.fillText(sides(f), x + 16, mid + 9);
  c.fillStyle = black;
  if (f.money) {
    c.font = `700 38px ${f.font}`;
    c.fillText(f.money, 64, 470);
  }
  foot(c, f, { text: black, muted: thin(black, 0.75) });
}
