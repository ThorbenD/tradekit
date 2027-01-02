// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** The few shapes that more than one of the share card's designs draws. */
import type { Ctx } from './face';

const TAU = Math.PI * 2;
/** A number from 0 to 1 that is always the same for `i`. */
export const chance = (i: number): number => {
  const v = Math.sin(i * 127.1 + 11.7) * 43758.5453;
  return v - Math.floor(v);
};

export function disc(c: Ctx, x: number, y: number, r: number, fill: string, ry = r): void {
  c.beginPath();
  c.ellipse(x, y, Math.max(0, r), Math.max(0, ry), 0, 0, TAU);
  c.fillStyle = fill;
  c.fill();
}
export function shape(c: Ctx, d: string, fill: string): void {
  c.fillStyle = fill;
  c.fill(new Path2D(d));
}
/** A block with its corners rounded. */
export function slab(c: Ctx, x: number, y: number, w: number, h: number, r: number, fill: string): void {
  c.beginPath();
  c.roundRect(x, y, w, h, r);
  c.fillStyle = fill;
  c.fill();
}
