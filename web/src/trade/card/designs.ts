// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { brand as product } from '../../brand';
/**
 * The share card's designs. Each draws the whole card at a moment of its loop, `t` from 0 to 1, and
 * ends where it began, so a GIF of it runs on without a jump. All of it is drawn here, from shapes:
 * nothing is downloaded, and nobody else's picture is on it. Each has a face for a gain and one for a loss;
 * where a price is drawn going somewhere it goes where it went, so a short gains on its way down.
 */
import { edge, fit, INK, rose, sizeOf, words, type Ctx, type Face, type Ink } from './face';
import { chance, disc, shape, slab } from './shapes';
import { banknote, chart, classic, contour, minimal, poster, statement } from './plain';

export interface Design {
  id: string;
  name: string;
  /** How long its loop is; 0 for one that stands still. */
  ms: number;
  /** The moment a still picture of it shows. */
  pose: number;
  draw(c: Ctx, f: Face, t: number): void;
}

/** Where a scene stands on a wide card, right of the words. */
const ROOM = 560;

/** How far the card goes round a scene, in the scene's own measure, which is the wide card's. */
interface Stage {
  tall: boolean;
  left: number;
  right: number;
  top: number;
  foot: number;
  /** The lines between which it thins out under a tall card's words. */
  fade: [number, number];
}
/**
 * Draws a scene: on a wide card where it is, and on a tall one under the words, `k` times as large, its
 * point `x`, `y` in the middle of the place there. `dark`: its foot is, as the prices are written over it.
 */
function stage(c: Ctx, f: Face, [x, y, k]: readonly [number, number, number], draw: (s: Stage) => void, dark = true): void {
  const [w, h] = sizeOf(f.tall);
  if (!f.tall) return draw({ tall: false, left: 0, right: w, top: 0, foot: h, fade: [0, 0] });
  const MID = 910;
  const at = (v: number) => y + (v - MID) / k;
  c.save();
  c.translate(w / 2 - x * k, MID - y * k);
  c.scale(k, k);
  draw({ tall: true, left: x - w / 2 / k, right: x + w / 2 / k, top: at(0), foot: at(h), fade: [at(600), at(740)] });
  c.restore();
  if (!dark) return;
  const g = c.createLinearGradient(0, 1130, 0, 1230);
  g.addColorStop(0, 'rgba(6,8,10,0)');
  g.addColorStop(1, 'rgba(6,8,10,0.84)');
  c.fillStyle = g;
  c.fillRect(0, 1130, w, h - 1130);
}

/** The ground from top to foot. */
function ground(c: Ctx, s: Stage, top: string, foot: string): void {
  const g = c.createLinearGradient(0, s.top, 0, s.foot);
  g.addColorStop(0, top);
  g.addColorStop(1, foot);
  c.fillStyle = g;
  c.fillRect(s.left, s.top, s.right - s.left, s.foot - s.top);
}
/** The ground again over what was drawn, so that nothing runs under the words: on a wide card left of `from`, thinning out until `to`; on a tall one from its top down. */
function clear(c: Ctx, s: Stage, top: string, foot: string, from: number, to: number): void {
  const g = c.createLinearGradient(0, s.top, 0, s.foot);
  if (s.tall) {
    const [a, b] = s.fade.map((v) => (v - s.top) / (s.foot - s.top)) as [number, number];
    // The ground's own colour at that height, so that it is not seen.
    const rgb = (p: number, thin: number) => `rgba(${[1, 3, 5].map((i) => Math.round(Number.parseInt(top.slice(i, i + 2), 16) * (1 - p) + Number.parseInt(foot.slice(i, i + 2), 16) * p)).join()},${thin})`;
    g.addColorStop(0, rgb(0, 1));
    g.addColorStop(a, rgb(a, 1));
    g.addColorStop(b, rgb(b, 0));
    c.fillStyle = g;
    c.fillRect(s.left, s.top, s.right - s.left, s.fade[1] - s.top);
    return;
  }
  g.addColorStop(0, top);
  g.addColorStop(1, foot);
  c.fillStyle = g;
  c.fillRect(0, 0, from, s.foot);
  // In strips as wide as whole pixels, whatever the canvas's scale: no seam between two.
  const px = 1 / c.getTransform().a;
  const step = Math.max(1, Math.round(6 / px)) * px;
  for (let x = Math.floor(from / px) * px; x < to; x += step) {
    c.globalAlpha = Math.min(1, Math.max(0, 1 - (x - from + step / 2) / (to - from)));
    c.fillRect(x, 0, step, s.foot);
  }
  c.globalAlpha = 1;
}
// ---------------------------------------------------------------- receipt

function receipt(c: Ctx, f: Face, t: number): void {
  const up = f.gain;
  stage(c, f, [898, 308, 1.35], (s) => {
    ground(c, s, up ? '#14290f' : '#33121a', up ? '#0a1408' : '#180a0e');
    const rows: ([string, string] | string)[] = [
      product.name.toUpperCase(),
      up ? '* PAID IN FULL *' : '* TUITION FEE *',
      '-',
      [`1 x ${f.long ? 'LONG' : 'SHORT'}`, f.name],
      ...(f.leverage ? [['LEVERAGE', f.leverage] as [string, string]] : []),
      ...(f.prices ?? []).map(([k, v]) => [k.toUpperCase(), v] as [string, string]),
      ['DATE', f.day.toUpperCase()],
      '-',
      ['TOTAL', f.pct],
      ...(f.money ? [['', f.money] as [string, string]] : []),
      '|',
      up ? 'THANK YOU, COME AGAIN' : 'NO REFUNDS',
    ];
    const [X, TOP, WIDE] = [812, 150, 300];
    const tall = (r: (typeof rows)[number], i: number) => (i === 0 ? 40 : r === '-' ? 18 : r === '|' ? 50 : Array.isArray(r) && r[0] === 'TOTAL' ? 36 : 25);
    const whole = rows.reduce((n, r, i) => n + tall(r, i), 0) + 38;
    // Printed a line at a time, left hanging, then torn off.
    const p = t < 0.5 ? Math.ceil((t / 0.5) * 14) / 14 : 1;
    const torn = t > 0.93 ? (t - 0.93) / 0.07 : 0;
    const out = 26 + (whole - 26) * p;
    c.save();
    c.beginPath();
    c.rect(X - 40, TOP, WIDE + 80, s.foot - TOP);
    c.clip();
    c.translate(0, TOP + out - whole + torn * torn * 560);
    // The paper, its foot cut in teeth.
    let d = `M${X} 0H${X + WIDE}V${whole}`;
    for (let x = X + WIDE; x > X; x -= 20) d += `L${x - 10} ${whole - 11}L${x - 20} ${whole}`;
    shape(c, `${d}Z`, '#f6f3e8');
    let y = 20;
    c.textBaseline = 'middle';
    rows.forEach((r, i) => {
      const h = tall(r, i);
      const mid = y + h / 2;
      y += h;
      c.fillStyle = '#23231f';
      if (r === '-') {
        for (let x = X + 20; x < X + WIDE - 20; x += 13) c.fillRect(x, mid - 1, 7, 2);
        return;
      }
      if (r === '|') {
        for (let x = X + 34, k = 0; x < X + WIDE - 38; k++) {
          const w = 2 + Math.floor(chance(k) * 4);
          c.fillRect(x, mid - 18, w, 36);
          x += w + 2 + Math.floor(chance(k + 70) * 4);
        }
        return;
      }
      if (typeof r === 'string') {
        c.textAlign = 'center';
        fit(c, f.font, i === 0 ? 800 : 600, i === 0 ? 30 : 17, r, WIDE - 40);
        c.fillText(r, X + WIDE / 2, mid);
        return;
      }
      const big = r[0] === 'TOTAL';
      c.font = `${big ? 800 : 500} ${big ? 24 : 16}px ${f.font}`;
      const name = c.measureText(r[0]).width;
      c.textAlign = 'left';
      c.fillText(r[0], X + 20, mid);
      if (big || !r[0]) c.fillStyle = up ? '#3a7d00' : '#d0142b';
      c.textAlign = 'right';
      fit(c, f.font, big ? 800 : 600, big ? 24 : 16, r[1], WIDE - 52 - name);
      c.fillText(r[1], X + WIDE - 20, mid);
    });
    c.restore();
    // What prints it, its light on while it does.
    slab(c, X - 34, TOP - 34, WIDE + 68, 44, 10, '#2a2f36');
    slab(c, X - 34, TOP - 34, WIDE + 68, 14, 7, '#424a55');
    slab(c, X - 10, TOP - 2, WIDE + 20, 7, 3, '#0c0e11');
    disc(c, X + WIDE + 14, TOP - 9, 5, p < 1 && Math.floor(t * 30) % 2 ? '#ffc531' : '#93dc12');
  }, false);
  words(c, f, INK, { room: ROOM, foot: 'none', quip: up ? 'KEEP THIS FOR YOUR RECORDS' : 'THE MARKET THANKS YOU' });
  c.fillStyle = INK.muted;
  c.font = `400 ${f.tall ? 25 : 20}px ${f.font}`;
  c.textAlign = 'left';
  c.fillText(product.name, 64, f.tall ? 1286 : 566);
}

// ----------------------------------------------------------------

export const DESIGNS: readonly Design[] = [
  { id: 'classic', name: 'Classic', ms: 0, pose: 0, draw: classic },
  { id: 'chart', name: 'Chart', ms: 0, pose: 0, draw: chart },
  { id: 'minimal', name: 'Minimal', ms: 0, pose: 0, draw: minimal },
  { id: 'contour', name: 'Contour', ms: 0, pose: 0, draw: contour },
  { id: 'banknote', name: 'Banknote', ms: 0, pose: 0, draw: banknote },
  { id: 'statement', name: 'Statement', ms: 0, pose: 0, draw: statement },
  { id: 'poster', name: 'Poster', ms: 0, pose: 0, draw: poster },
  { id: 'receipt', name: 'Receipt', ms: 4000, pose: 0.7, draw: receipt },
];

/** Your own picture behind the words: `x` and `y`, from 0 to 1, are the part of it kept where it is not of the card's shape. None yet, the ground alone. */
export function drawOwn(c: Ctx, f: Face, picture: { of: CanvasImageSource; w: number; h: number } | null, at: { x: number; y: number }): void {
  const [W, H] = sizeOf(f.tall);
  c.fillStyle = '#070907';
  c.fillRect(0, 0, W, H);
  if (picture) {
    const k = Math.max(W / picture.w, H / picture.h);
    c.imageSmoothingQuality = 'high';
    c.drawImage(picture.of, (W - picture.w * k) * at.x, (H - picture.h * k) * at.y, picture.w * k, picture.h * k);
  }
  // Dark enough where the words are for any picture, and hardly where they are not.
  const side = f.tall ? c.createLinearGradient(0, 0, 0, H) : c.createLinearGradient(0, 0, W, 0);
  for (const [at, a] of f.tall ? ([[0, 0.8], [0.38, 0.64], [0.58, 0.08], [1, 0.08]] as const) : ([[0, 0.86], [0.45, 0.62], [0.8, 0.08], [1, 0.08]] as const)) side.addColorStop(at, `rgba(5,8,6,${a})`);
  c.fillStyle = side;
  c.fillRect(0, 0, W, H);
  for (const [from, to] of [[0, 150], [H, H - (f.tall ? 260 : 170)]] as const) {
    const g = c.createLinearGradient(0, from, 0, to);
    g.addColorStop(0, 'rgba(5,8,6,0.72)');
    g.addColorStop(1, 'rgba(5,8,6,0)');
    c.fillStyle = g;
    c.fillRect(0, Math.min(from, to), W, Math.abs(from - to));
  }
  edge(c, f, f.gain ? `${INK.bull}88` : `${INK.bear}88`);
  words(c, f, { ...INK, muted: '#d3dad5' }, { room: 640 });
}
