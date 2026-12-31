// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** The page's side of card/gif-worker: a card drawn frame by frame into a GIF, and one of yours read. */
import { type Ctx, H, W } from './face';
import type { Ask, Told } from './gif-worker';

/** A picture behind the words: one frame, or those of a loop `ms` long. */
export interface Picture {
  w: number;
  h: number;
  ms: number;
  frames: CanvasImageSource[];
}

function open() {
  const worker = new Worker(new URL('./gif-worker.ts', import.meta.url), { type: 'module', name: 'tradoor-gif' });
  let answer: (t: Told) => void = () => {};
  worker.onmessage = ({ data }: MessageEvent<Told>) => answer(data);
  worker.onerror = () => answer({ kind: 'no' });
  return {
    ask: (what: Ask, with_: Transferable[] = []) =>
      new Promise<Told>((done) => {
        answer = done;
        worker.postMessage(what, with_);
      }),
    end: () => worker.terminate(),
  };
}

/** Null for a file that is no GIF, or one its worker could not read. */
export async function readMoving(file: ArrayBuffer): Promise<Picture | null> {
  const worker = open();
  const told = await worker.ask({ kind: 'read', file, w: 800, h: 420 });
  worker.end();
  return told.kind === 'read' ? told : null;
}

/** How wide a GIF is: a photograph's is smaller, as each of its frames is new all over. */
export const WIDE = { drawn: 960, photo: 640 };

/**
 * The card as a GIF, `draw` drawing it at each moment of its loop. The frames are drawn here, where
 * the page's letters are, one while the worker packs the last, so the page answers all the while.
 * `told` hears how far it is, from 0 to 1. Null when it failed, or `off` was called.
 */
export async function makeGif(draw: (c: Ctx, t: number) => void, o: { ms: number; frames: number; pose: number; photo: boolean }, told: (part: number) => void, off: AbortSignal): Promise<Blob | null> {
  const w = o.photo ? WIDE.photo : WIDE.drawn;
  const h = (w * H) / W;
  const canvas = document.createElement('canvas');
  [canvas.width, canvas.height] = [w, h];
  const c = canvas.getContext('2d', { alpha: false, willReadFrequently: true })!;
  c.scale(w / W, h / H);
  const shoot = (t: number): ArrayBuffer => {
    draw(c, t);
    return c.getImageData(0, 0, w, h).data.buffer as ArrayBuffer;
  };
  const worker = open();
  try {
    // Its colours are picked from what it shows over the loop, the moment of its still picture among them.
    const samples: ArrayBuffer[] = [];
    for (const t of [o.pose, 0, 0.2, 0.4, 0.6, 0.8]) {
      samples.push(shoot(t));
      await new Promise((r) => setTimeout(r));
      if (off.aborted) return null;
    }
    let packed = worker.ask({ kind: 'start', w, h, samples, photo: o.photo }, samples);
    for (let i = 0; i < o.frames; i++) {
      const px = shoot(i / o.frames);
      if ((await packed).kind !== 'more' || off.aborted) return null;
      told(i / o.frames);
      packed = worker.ask({ kind: 'frame', px, ms: o.ms / o.frames }, [px]);
    }
    if ((await packed).kind !== 'more') return null;
    const made = await worker.ask({ kind: 'end' });
    return made.kind === 'gif' && !off.aborted ? new Blob([made.file], { type: 'image/gif' }) : null;
  } finally {
    worker.end();
  }
}
