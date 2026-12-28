/// <reference lib="deno.ns" />
import { assertEquals } from 'jsr:@std/assert@1';
import { OpenInterestFeed, OI_VENUES } from './open-interest.ts';
import { readServed, Served } from './served.ts';

const VELO8 = OI_VENUES.slice(0, 8).join(',');

Deno.test('a script may name the venues of the open interest it reads', () => {
  assertEquals(readServed(`oi@${VELO8}`), { kind: 'oi', coin: null, venues: VELO8.split(',') });
});

Deno.test('a script reading the open interest a pane of the chart follows asks nothing of its own', async () => {
  const asked: string[] = [];
  const real = globalThis.fetch;
  const step = 15 * 60_000;
  const now = Math.floor(Date.now() / step) * step;
  globalThis.fetch = ((url: string) => {
    asked.push(url);
    return Promise.resolve(new Response(JSON.stringify({ time: [now - step, now], open: [1, 2], high: [1, 2], low: [1, 2], close: [1, 2] })));
  }) as typeof fetch;
  const feed = new OpenInterestFeed(() => {});
  let due = 0;
  const served = new Served('oi', 'BTC', () => (due += 1), VELO8.split(','));
  try {
    feed.follow('BTC', step, now - 10 * step, 255);
    const time = Float64Array.from([now - step, now]);
    const out = new Float64Array(6 * 2);
    served.columns(time, out, 0);
    await new Promise((r) => setTimeout(r, 0));
    served.columns(time, out, 0);
    assertEquals(asked.length, 1, 'only the pane asked');
    assert(due > 0, 'the script ran again once the pane had it');
    assertEquals(served.steps.time, [now - step, now]);
  } finally {
    feed.stop();
    served.stop();
    globalThis.fetch = real;
  }
});

Deno.test('a script follows the open interest on when the pane folds, and the pane again when it opens', async () => {
  const asked: string[] = [];
  const real = globalThis.fetch;
  const step = 15 * 60_000;
  const now = Math.floor(Date.now() / step) * step;
  let close = 1;
  globalThis.fetch = ((url: string) => {
    asked.push(url);
    const c = close;
    return Promise.resolve(new Response(JSON.stringify({ time: [now - step, now], open: [c, c], high: [c, c], low: [c, c], close: [c, c] })));
  }) as typeof fetch;
  const feed = new OpenInterestFeed(() => {});
  let due = 0;
  const served = new Served('oi', 'BTC', () => (due += 1), VELO8.split(','));
  const time = Float64Array.from([now - step, now]);
  const out = new Float64Array(6 * 2);
  const tick = () => new Promise((r) => setTimeout(r, 0));
  try {
    feed.follow('BTC', step, now - 10 * step, 255);
    served.columns(time, out, 0);
    await tick();
    served.columns(time, out, 0);
    assertEquals(asked.length, 1, 'only the pane asked');
    // Folded: the pane stops; the script is told, and asks for its own.
    const before = due;
    close = 2;
    feed.stop();
    assert(due > before, 'the script runs again once the pane has stopped');
    served.columns(time, out, 0);
    await tick();
    assertEquals(asked.length, 2, 'the script asks once of its own');
    assertEquals(served.steps.cols[3], [2, 2], 'and reads what it got');
    // Opened again: the pane asks, the script reads from it and stops its own.
    close = 3;
    feed.follow('BTC', step, now - 10 * step, 255);
    served.columns(time, out, 0);
    await tick();
    served.columns(time, out, 0);
    assertEquals(asked.length, 3, 'the pane asked, the script did not again');
    assertEquals(served.steps.cols[3], [3, 3], 'the script follows the pane again');
  } finally {
    feed.stop();
    served.stop();
    globalThis.fetch = real;
  }
});

function assert(ok: boolean, message: string): void {
  if (!ok) throw new Error(message);
}
