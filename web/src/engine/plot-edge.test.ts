/// <reference lib="deno.ns" />
import { assertEquals } from 'jsr:@std/assert@1';
import { edgeTimes, plotLocal } from './plot-edge.ts';

Deno.test("the plot's left edge is asked where the plot starts on the page, past a gutter or axis on its left", () => {
  const asked: number[] = [];
  const at = (x: number) => (asked.push(x), x);
  assertEquals(edgeTimes(at, 62), [62, 1e9]);
  assertEquals(asked, [62, 1e9]);
  assertEquals(edgeTimes(at, 0)[0], 0);
});

Deno.test("a pointer on the page is read in the plot's own x", () => {
  assertEquals(plotLocal(100, [0, 0, 0, 0, 0, 0, 0, 500, 300, 62]), 38);
  assertEquals(plotLocal(100, [0, 0, 0, 0, 0, 0, 0, 500, 300]), 100);
  assertEquals(plotLocal(100, null), 100);
});
