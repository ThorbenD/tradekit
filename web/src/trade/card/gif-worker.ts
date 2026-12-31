// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="webworker" />
/**
 * GIFs off the page's thread: one of yours read into the pictures a card is drawn with, or a card's
 * frames written into one. A worker does one of the two and is then done with.
 */
import { coloursOf, gifMaker, type GifMaker } from './gif';
import { momentsOf, readGif } from './gif-read';

export type Ask =
  | { kind: 'read'; file: ArrayBuffer; w: number; h: number }
  | { kind: 'start'; w: number; h: number; samples: ArrayBuffer[]; photo: boolean }
  | { kind: 'frame'; px: ArrayBuffer; ms: number }
  | { kind: 'end' };
export type Told = { kind: 'read'; w: number; h: number; ms: number; frames: ImageBitmap[] } | { kind: 'more' } | { kind: 'gif'; file: ArrayBuffer } | { kind: 'no' };

declare const self: DedicatedWorkerGlobalScope;
const tell = (t: Told, with_: Transferable[] = []) => self.postMessage(t, with_);

/** At most this many pictures of a GIF, over at most this long: what a phone holds, and what a post takes. */
const [MOST, LONGEST] = [60, 8000];

/** Its frames, as large as covers `w` × `h` and no larger than they are. */
function read(file: ArrayBuffer, w: number, h: number): void {
  const gif = readGif(new Uint8Array(file));
  if (!gif) return tell({ kind: 'no' });
  const usual = [...gif.times].sort((a, b) => a - b)[gif.times.length >> 1]!;
  const { step, pick } = momentsOf(gif.times, Math.min(200, Math.max(60, usual)), MOST, LONGEST);
  const whole = new OffscreenCanvas(gif.w, gif.h);
  const on = whole.getContext('2d')!;
  const k = Math.min(1, Math.max(w / gif.w, h / gif.h));
  const wanted = new Set(pick);
  const made = new Map<number, ImageBitmap>();
  let i = 0;
  for (const f of gif.frames()) {
    if (wanted.has(i)) {
      on.putImageData(new ImageData(f.px, gif.w, gif.h), 0, 0);
      const small = new OffscreenCanvas(Math.max(1, Math.round(gif.w * k)), Math.max(1, Math.round(gif.h * k)));
      const c = small.getContext('2d')!;
      c.imageSmoothingQuality = 'high';
      c.drawImage(whole, 0, 0, small.width, small.height);
      made.set(i, small.transferToImageBitmap());
    }
    if (++i > pick.at(-1)!) break;
  }
  // A frame that stands long is one picture, shown at several moments.
  const frames = pick.map((p) => made.get(p)!);
  tell({ kind: 'read', w: gif.w, h: gif.h, ms: step * pick.length, frames }, [...made.values()]);
}

let gif: GifMaker | undefined;
self.onmessage = ({ data }: MessageEvent<Ask>) => {
  if (data.kind === 'read') return read(data.file, data.w, data.h);
  if (data.kind === 'start') gif = gifMaker(data.w, data.h, coloursOf(data.samples.map((s) => new Uint8ClampedArray(s))), data.photo ? { grain: 14, calm: 10 } : {});
  else if (data.kind === 'frame') gif!.add(new Uint8ClampedArray(data.px), data.ms);
  else {
    const file = gif!.end().buffer;
    return tell({ kind: 'gif', file }, [file]);
  }
  tell({ kind: 'more' });
};
