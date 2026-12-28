// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/** A pasted Bybit key in the trade worker: one made for Tradoor Terminal is good from tradoor's server alone, and is kept as bound to it. */
import { assertEquals } from 'jsr:@std/assert';
import { connect } from './connect.ts';
import { BYBIT } from './core/bybit.ts';
import { compiled } from './core/checks.ts';
import { tried } from './core/hub.ts';
import type { AccountRef } from './protocol.ts';
import type { Env } from './venues/common.ts';

const GOOD = { retCode: 0, result: { uta: 1, readOnly: 0, permissions: { ContractTrade: ['Order', 'Position'], Wallet: [] }, ips: ['203.0.113.7'] } };
const ELSEWHERE = { retCode: 10010, retMsg: 'Unmatched IP' };

/** Bybit's answer to this browser, and to tradoor's server; what was asked, and what was kept. */
async function run(here: unknown, there: unknown) {
  const asked: string[] = [];
  const kept: Omit<AccountRef, 'id' | 'created'>[] = [];
  const real = globalThis.fetch;
  globalThis.fetch = ((url: string) => {
    const relayed = url.startsWith('/api/trade/bybit');
    if (!url.includes('/market/')) asked.push(relayed ? 'server' : 'Bybit');
    return Promise.resolve(Response.json(url.includes('/market/') ? { time: Date.now() } : relayed ? there : here));
  }) as typeof fetch;
  try {
    const env = { say() {}, activity: () => () => {}, secret: async () => null, auth: () => ({}) } as unknown as Env;
    const no = await connect(
      { tried: (_, network, key, bound) => tried(BYBIT, compiled(), network, env, key, bound), keep: (ref) => (kept.push(ref), Promise.resolve(null)), auth: () => ({}) },
      'bybit',
      'mainnet',
      'Mine',
      { k: 'by_1', s: 's' },
    );
    return { no, asked, bound: kept.map((r) => r.bound === true) };
  } finally {
    globalThis.fetch = real;
  }
}

Deno.test("a key made for Tradoor Terminal is tried through tradoor's server, and kept as bound to it", async () => {
  assertEquals(await run(ELSEWHERE, GOOD), { no: null, asked: ['Bybit', 'server'], bound: [true] });
});

Deno.test('a key good from this browser never goes through the server', async () => {
  assertEquals(await run(GOOD, ELSEWHERE), { no: null, asked: ['Bybit'], bound: [false] });
});

Deno.test('a key bound to some other address is refused in words, and not kept', async () => {
  assertEquals(await run(ELSEWHERE, ELSEWHERE), { no: 'This API key is bound to another IP address: on Bybit, take its IP addresses off', asked: ['Bybit', 'server'], bound: [] });
});
