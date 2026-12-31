// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** What a share card says, and the words every design of it writes the same way: 1200 × 630, the size a post shows whole. */
import type { ExchangeMark } from '../../lib/exchange-marks';
import { price } from '../format';
import { isUsdc, VENUE_NAME, type Venue } from '../protocol';

/** What the card shows: a position held, or a trade closed. */
export interface Shot {
  coin: string;
  long: boolean;
  /** Unknown for a trade closed whose leverage the account no longer says: then left off. */
  leverage: number | null;
  /** Its return as a fraction: on the margin where the leverage is known, else the price's move. */
  pct: number;
  pnl: number;
  entry: number;
  last: number | null;
  /** Mark for a position held, Exit for a trade closed. */
  closed: boolean;
  venue: Venue;
  /** When it closed; now for a position held. */
  at?: number;
}

export const [W, H] = [1200, 630];
export type Ctx = CanvasRenderingContext2D;

/** The shot in the words and figures drawn. */
export interface Face {
  name: string;
  long: boolean;
  leverage: string | null;
  gain: boolean;
  /** Its return, `+93.24%`. */
  pct: string;
  /** Null where it is not to be shown, as with the prices. */
  money: string | null;
  prices: [string, string][] | null;
  venue: Venue;
  day: string;
  logo: HTMLImageElement | null;
  mark: ExchangeMark | null;
  font: string;
}

export function faceOf(p: Shot, show: { money: boolean; prices: boolean }, art: Pick<Face, 'logo' | 'mark' | 'font'>): Face {
  const gain = p.pnl >= 0;
  return {
    name: isUsdc(p.coin) ? p.coin : `${p.coin}-PERP`,
    long: p.long,
    leverage: p.leverage ? `${p.leverage}×` : null,
    gain,
    pct: `${p.pct >= 0 ? '+' : '−'}${Math.abs(p.pct * 100).toFixed(2)}%`,
    money: show.money ? `${gain ? '+' : '−'}$${Math.abs(p.pnl).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}` : null,
    prices: show.prices ? [['Entry', price(p.entry)], [p.closed ? 'Exit' : 'Mark', price(p.last)]] : null,
    venue: p.venue,
    day: new Date(p.at ?? Date.now()).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' }),
    ...art,
  };
}

export interface Ink {
  bull: string;
  bear: string;
  text: string;
  muted: string;
}
/** The designs' own colours, whatever the theme: their grounds are their own too. */
export const INK: Ink = { bull: '#aafd35', bear: '#ff4d5f', text: '#eef2ee', muted: '#a3aca6' };

/** The exchange's own mark, its paths filled in a square of `size` at x, y. */
export function drawMark(c: Ctx, m: ExchangeMark, x: number, y: number, size: number): void {
  c.save();
  c.translate(x, y);
  c.scale(size / m.box, size / m.box);
  for (const p of m.paths) {
    c.save();
    if (p.t) (c.translate(p.t[0], p.t[1]), c.scale(p.t[2], p.t[2]));
    c.fillStyle = p.fill;
    c.fill(new Path2D(p.d));
    c.restore();
  }
  c.restore();
}

/** `size`, or as much smaller as `text` needs to be no wider than `room`. */
export function fit(c: Ctx, font: string, weight: number, size: number, text: string, room: number): number {
  c.font = `${weight} ${size}px ${font}`;
  const w = c.measureText(text).width;
  const fits = w > room ? Math.floor((size * room) / w) : size;
  c.font = `${weight} ${fits}px ${font}`;
  return fits;
}

/**
 * The words. `room`: how wide the coin and its return may be, a picture standing right of them.
 * `quip`: a line of the design's own over the coin. `foot`: where the prices and the day are, over the
 * whole width, or all on the left where a picture has the right, or not at all.
 */
export function words(c: Ctx, f: Face, ink: Ink, { room = W - 128, quip = '', foot = 'wide' as 'wide' | 'left' | 'none' } = {}): void {
  const { font } = f;
  const { bull, text, muted } = ink;
  const tone = f.gain ? ink.bull : ink.bear;
  c.textBaseline = 'alphabetic';
  c.textAlign = 'left';
  if (f.logo) c.drawImage(f.logo, 64, 56, 56, 56);
  c.fillStyle = bull;
  c.font = `700 34px ${font}`;
  c.fillText('tradoor', f.logo ? 134 : 64, 96);
  c.fillStyle = muted;
  c.font = `400 20px ${font}`;
  c.textAlign = 'right';
  if (f.venue === 'paper') {
    // Training's: a stamp that says so, its letters' capitals in the box's exact middle, and where its prices came from.
    c.font = `700 22px ${font}`;
    const word = 'TRAINING';
    const cap = c.measureText('H').actualBoundingBoxAscent;
    const bw = c.measureText(word).width + 32;
    const bh = 44;
    const mid = 84;
    c.strokeStyle = bull;
    c.lineWidth = 2;
    c.strokeRect(W - 64 - bw + 1, mid - bh / 2, bw - 2, bh);
    c.fillStyle = bull;
    c.fillText(word, W - 64 - 16, mid + cap / 2);
    c.fillStyle = muted;
    c.font = `400 18px ${font}`;
    // A picture has that place where there is one: the stamp says enough.
    if (!quip) c.fillText("Paper trade at Binance's prices", W - 64, mid + bh / 2 + 30);
  } else {
    // The exchange by its name and its own mark, the mark to the name's left. Test or real money is not said.
    const venue = VENUE_NAME[f.venue];
    c.fillText(venue, W - 64, 92);
    // The mark's middle on the name's capitals' middle, not on its line box.
    const cap = c.measureText('H').actualBoundingBoxAscent;
    if (f.mark) drawMark(c, f.mark, W - 64 - c.measureText(venue).width - 44, 92 - cap / 2 - 17, 34);
  }
  c.textAlign = 'left';
  if (quip) {
    c.font = `600 19px ${font}`;
    c.fillStyle = muted;
    c.fillText(quip, 64, 158);
  }
  // The coin, the side, the leverage: on one line, as large as the room has.
  const side = f.long ? 'LONG' : 'SHORT';
  c.font = `700 26px ${font}`;
  const sw = c.measureText(side).width + 36;
  const lw = f.leverage ? c.measureText(f.leverage).width + 18 : 0;
  const size = fit(c, font, 700, 64, f.name, room - 28 - sw - lw);
  c.fillStyle = text;
  c.fillText(f.name, 64, 230);
  const x0 = 64 + c.measureText(f.name).width + 28;
  // Level with the name's capitals, whatever size it came to.
  const mid = 230 - (size / 64) * 20;
  c.fillStyle = f.long ? ink.bull : ink.bear;
  c.fillRect(x0, mid - 24, sw, 48);
  c.fillStyle = '#070907';
  c.font = `700 26px ${font}`;
  c.fillText(side, x0 + 18, mid + 10);
  c.fillStyle = muted;
  if (f.leverage) c.fillText(f.leverage, x0 + sw + 18, mid + 10);
  // The result, large.
  c.fillStyle = tone;
  fit(c, font, 700, 132, f.pct, room + 8);
  c.fillText(f.pct, 60, 390);
  if (f.money) {
    fit(c, font, 600, 36, f.money, room);
    c.fillText(f.money, 64, 450);
  }
  if (foot === 'none') return;
  const up = foot === 'left' ? 18 : 0;
  f.prices?.forEach(([name, value], i) => {
    c.font = `400 22px ${font}`;
    c.fillStyle = muted;
    c.fillText(name, 64 + i * 280, 528 - up);
    c.fillStyle = text;
    c.font = `600 30px ${font}`;
    c.fillText(value, 64 + i * 280, 566 - up);
  });
  c.fillStyle = muted;
  if (foot === 'left') {
    c.font = `400 18px ${font}`;
    c.fillText(`tradoorterminal.com  ${f.day}`, 64, f.prices ? 594 : 566);
    return;
  }
  c.textAlign = 'right';
  c.font = `400 20px ${font}`;
  c.fillText(f.day, W - 64, 566);
  c.fillText('tradoorterminal.com', W - 64, 536);
  c.textAlign = 'left';
}
