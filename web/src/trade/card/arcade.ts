// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** The card as an old arcade machine's screen: 300 × 158 fat pixels, its letters and figures of 5 × 7 dots. */
import { VENUE_NAME } from '../protocol';
import { blank, brand, type Ctx, type Face, H, W } from './face';
import { chance, round } from './owl';

/** Each letter's five columns, the top dot the lowest bit. */
const DOTS: Record<string, string> = {
  0: '3e5149453e', 1: '00427f4000', 2: '4261514946', 3: '2141454b31', 4: '1814127f10', 5: '2745454539', 6: '3c4a494930', 7: '0171090503', 8: '3649494936', 9: '064949291e',
  A: '7e1111117e', B: '7f49494936', C: '3e41414122', D: '7f4141221c', E: '7f49494941', F: '7f09090901', G: '3e4149497a', H: '7f0808087f', I: '00417f4100', J: '2040413f01',
  K: '7f08142241', L: '7f40404040', M: '7f020c027f', N: '7f0408107f', O: '3e4141413e', P: '7f09090906', Q: '3e4151215e', R: '7f09192946', S: '4649494931', T: '01017f0101',
  U: '3f4040403f', V: '1f2040201f', W: '3f4038403f', X: '6314081463', Y: '0708700807', Z: '6151494543',
  '+': '08083e0808', '-': '0808080808', '−': '0808080808', '.': '0060600000', ',': '0050300000', '%': '2313086462', $: '242a7f2a12', '×': '2214081422', '!': '00005f0000', '?': '0201510906', ':': '0036360000', '/': '2010080402', '—': '0808080808', ' ': '0000000000',
};
const widthOf = (text: string, size: number) => (text.length * 6 - 1) * size;

/** Text of dots, `size` fat pixels each; a coin named in letters there are no dots for is written in the page's own. */
function dots(c: Ctx, font: string, text: string, x: number, y: number, size: number, color: string, align: 'left' | 'right' | 'center' = 'left'): number {
  const all = text.toUpperCase();
  c.fillStyle = color;
  if ([...all].some((l) => !DOTS[l])) {
    c.font = `700 ${size * 8}px ${font}`;
    c.textAlign = align;
    c.textBaseline = 'alphabetic';
    c.fillText(text, x, y + size * 7);
    return c.measureText(text).width;
  }
  const w = widthOf(all, size);
  let at = Math.round(align === 'right' ? x - w : align === 'center' ? x - w / 2 : x);
  for (const l of all) {
    const cols = DOTS[l]!;
    for (let k = 0; k < 5; k++) {
      const col = Number.parseInt(cols.slice(k * 2, k * 2 + 2), 16);
      // The dots over one another as one block: no seam between them at any scale.
      for (let row = 0; row < 7; row++) {
        if (!(col & (1 << row))) continue;
        let long = 1;
        while (col & (1 << (row + long))) long++;
        c.fillRect(at + k * size, y + row * size, size, long * size);
        row += long;
      }
    }
    at += 6 * size;
  }
  return w;
}

const COLOURS: Record<string, string> = { g: '#2f6b3b', l: '#aafd35', w: '#f4f8f6', k: '#0b0d10', o: '#ffb020', r: '#ff4d5f', d: '#a32436', b: '#8a5a3a', n: '#5e3a24', y: '#ffd84a', a: '#c98b12', m: '#b5533c', p: '#f0b89c' };
const OWL = ['l............l', 'll..........ll', '.lll.llll.lll.', '.gllllllllllg.', 'ggwwwllllwwwgg', 'gwwkkwllwkkwwg', 'gwwkkwoowkkwwg', 'ggwwwwoowwwwgg', '.ggggglloggg..', 'gggllllllllggg', 'gg.llgllgll.gg', 'g..lllgglll..g', '...llllllll...', '....oo..oo....'];
const BEAR = ['.bb......bb.', 'bnnb....bnnb', 'bnbbbbbbbbnb', '.bbbbbbbbbb.', 'bbkkbbbbkkbb', 'bbrkbbbbkrbb', 'bbbbnnnnbbbb', 'bbbnnkknnbbb', '.bbwnnnnwbb.', '..bbwwwwbb..'];
const BULL = ['w..........w', 'ww........ww', '.wwmmmmmmww.', 'mm.mmmmmm.mm', '.mmkkmmkkmm.', '..mrkmmkrm..', '..mmmmmmmm..', '..pppppppp..', '..pkpyypkp..', '...pwwwwp...'];
const COIN = ['.yyyy.', 'yyaayy', 'yayyyy', 'yyaayy', 'yyyyay', 'yyaayy', '.yyyy.'];
const HEART = ['.rr.rr.', 'rwrrrrr', 'rrrrrrr', '.rrrrr.', '..rrr..', '...r...'];

function sprite(c: Ctx, rows: readonly string[], x: number, y: number, size: number, tint?: string): void {
  rows.forEach((row, j) => {
    for (let i = 0; i < row.length; i++) {
      const k = row[i]!;
      if (k === '.') continue;
      let long = 1;
      while (row[i + long] === k) long++;
      c.fillStyle = tint ?? COLOURS[k]!;
      c.fillRect(Math.round(x) + i * size, Math.round(y) + j * size, long * size, size);
      i += long - 1;
    }
  });
}

/** The screen in its own few pixels, drawn on the card four times as large with nothing smoothed. */
let screen: Ctx | undefined;

export function arcade(card: Ctx, f: Face, t: number): void {
  const [w, h] = [W / 4, Math.ceil(H / 4)];
  screen ??= blank(w, h);
  const c = screen;
  const { font } = f;
  const [LIME, RED, WHITE, DIM, GOLD] = ['#aafd35', '#ff4d5f', '#f4f8f6', '#8b93b5', '#ffd84a'];
  const tone = f.gain ? LIME : RED;
  c.fillStyle = f.gain ? '#0a0b1e' : '#17080f';
  c.fillRect(0, 0, w, h);
  for (let i = 0; i < 46; i++) {
    c.fillStyle = i % 4 ? '#2c3160' : '#5a62a8';
    c.fillRect(Math.floor(chance(i) * w), Math.floor(round(t, 1 + (i % 2), chance(i + 80)) * h), 1, 1);
  }
  // Along the top: where the trade was. Who made it stands left of that, drawn on the card itself, as its mark has no fat pixels.
  dots(c, font, f.venue === 'paper' ? 'TRAINING' : VENUE_NAME[f.venue], w - 14, 14, 1, DIM, 'right');
  c.fillStyle = '#2c3160';
  c.fillRect(14, 25, w - 28, 1);
  // The coin and its side, then the score.
  const side = f.long ? 'LONG' : 'SHORT';
  const size = widthOf(f.name, 2) > 108 ? 1 : 2;
  const nw = dots(c, font, f.name, 14, 41 + (2 - size) * 3, size, WHITE);
  const x = 14 + nw + 7;
  c.fillStyle = f.long ? LIME : RED;
  c.fillRect(x, 42, widthOf(side, 1) + 6, 11);
  dots(c, font, side, x + 3, 44, 1, '#0b0d10');
  if (f.leverage) dots(c, font, f.leverage, x + widthOf(side, 1) + 12, 44, 1, DIM);
  dots(c, font, f.gain ? 'NEW HIGH SCORE' : 'FINAL SCORE', 14, 62, 1, f.gain && Math.floor(t * 16) % 2 ? WHITE : GOLD);
  const big = widthOf(f.pct, 4) <= 172 ? 4 : widthOf(f.pct, 3) <= 172 ? 3 : 2;
  dots(c, font, f.pct, 15, 75 + (4 - big) * 3 + 1, big, f.gain ? '#3d6b00' : '#6b1521');
  dots(c, font, f.pct, 14, 74 + (4 - big) * 3, big, tone);
  if (f.money) dots(c, font, f.money, 14, 108, widthOf(f.money, 2) > 172 ? 1 : 2, tone);
  f.prices?.forEach(([name, value], i) => {
    dots(c, font, name, 14 + i * 72, 129, 1, DIM);
    dots(c, font, value, 14 + i * 72, 139, 1, WHITE);
  });
  dots(c, font, 'TRADOORTERMINAL.COM', w - 14, 129, 1, DIM, 'right');
  dots(c, font, f.day, w - 14, 139, 1, DIM, 'right');
  const [mid, step, foe] = [245, Math.floor(t * 20), f.long ? BEAR : BULL];
  if (f.gain) {
    // The owl shoots coins up at those who bet the other way; each that is hit bursts.
    const at = [-24, 20, -2, 24, -20][Math.floor(t * 5) % 5]!;
    const p = (t * 5) % 1;
    for (let i = 0; i < 3; i++) {
      const bx = mid - 34 + i * 27 + (step % 2 ? 2 : 0);
      const hit = Math.abs(bx + 6 - (mid + at)) < 13 && p > 0.62;
      if (!hit) sprite(c, foe, bx - 1, 34 + (i % 2) * 4, 1);
      else
        for (let k = 0; k < 8; k++) {
          c.fillStyle = k % 2 ? GOLD : WHITE;
          const far = 4 + (p - 0.62) * 26;
          c.fillRect(Math.round(bx + 5 + Math.cos((k * Math.PI) / 4) * far), Math.round(40 + Math.sin((k * Math.PI) / 4) * far), 2, 2);
        }
    }
    if (p < 0.62) sprite(c, COIN, mid + at - 3, 86 - (p / 0.62) * 44, 1);
    sprite(c, OWL, mid + at * Math.min(1, 0.6 + p) - 14, 92 + (step % 2), 2);
  } else {
    // Lost: one of them jumps for joy over an owl that is a ghost of itself, and a count to put another coin in.
    sprite(c, foe, mid - 24, 34 + (step % 4 < 2 ? 0 : 3), 4);
    const left = 9 - Math.floor(t * 10);
    dots(c, font, 'GAME OVER', mid, 86, 1, RED, 'center');
    dots(c, font, `CONTINUE? ${left}`, mid, 98, 1, WHITE, 'center');
    if (step % 4 < 3) dots(c, font, 'INSERT COIN', mid, 110, 1, GOLD, 'center');
    for (let i = 0; i < 3; i++) sprite(c, HEART, mid - 12 + i * 9, 24 + 4, 1, i === 0 && step % 2 ? undefined : '#4a2030');
  }
  c.strokeStyle = tone;
  c.lineWidth = 1;
  c.strokeRect(5.5, 5.5, w - 11, h - 11);
  card.save();
  card.imageSmoothingEnabled = false;
  card.drawImage(c.canvas, 0, 0, w * 4, h * 4);
  card.restore();
  brand(card, f, WHITE, 56, 70, 2.1);
}
