/// <reference lib="deno.ns" />
/**
 * The kill switch pressed while an order still waits for its line, for the key
 * or for its turn: one that opens a position does not go after it, on any
 * exchange; one that closes does.
 */
import './alone.ts';
import { assertEquals, assertMatch } from 'jsr:@std/assert@1';
import { onCore } from '../core/checks.ts';
import { DEFAULT_GUARDS, type OrderRequest } from '../protocol.ts';
import { bitget } from './bitget.harness.ts';
import { rig } from './cex.harness.ts';
import { gate } from './gate.harness.ts';
import { hl } from './hl.harness.ts';
import { lt } from './lighter.harness.ts';

/** An account; whether an order went; and its line, there only once `open` is over. */
interface Held {
  c: any;
  went: () => boolean;
  /** Not on the core: what stands between an order and its line. */
  wait: (open: Promise<void>) => void;
}
const cex = (name: 'binance' | 'bybit' | 'okx', line: string, op: RegExp) => (): Held => {
  const r = rig(name);
  return { c: r.c, went: () => r.asked().some((s: any) => op.test(s.op)), wait: (open) => (r.c[line].soon = () => open.then(() => true)) };
};
const ALL: Record<string, () => Held> = {
  binance: cex('binance', 'orders', /^order\.place$/),
  bybit: cex('bybit', 'orders', /order\.create$|\/order\/create$/),
  okx: cex('okx', 'user', /^order$|\/trade\/order$/),
  bitget: () => {
    const { c, sent } = bitget();
    return { c, went: () => sent.some((m) => m.topic === 'place-order'), wait: (open) => (c.ready = open) };
  },
  gate: () => {
    const { c, sent } = gate({ lists: { '/positions': [], '/accounts': {} } });
    return { c, went: () => sent.some((m) => m.channel === 'futures.order_place'), wait: (open) => (c.ready = open) };
  },
  hyperliquid: () => {
    const { c, sent } = hl();
    return {
      ...{ c, went: () => sent.some((a) => a.type === 'order') },
      wait: (open) => {
        delete c.sendRaw;
        const ask = c.hub.request;
        Object.assign(c.hub, { nonces: { next: () => 1 }, signer: () => open.then(() => ({ hyperliquid: () => ({ r: new Uint8Array(32), s: new Uint8Array(32), v: 27 }) })), request: (what: string, b: any) => (what === 'action' ? (sent.push(b.action), Promise.reject(new Error('no answer'))) : ask(what, b)) });
      },
    };
  },
  lighter: () => {
    const { c, sent } = lt();
    return {
      ...{ c, went: () => sent.some((t) => t.op === 'order') },
      wait: (open) => {
        delete c.send;
        c.line = open;
        c.nonce = 1;
        Object.assign(c.hub, { api: { chain: 1 }, signer: async () => (t: any) => (t.op === 'order' && sent.push(t), { txType: 14, txInfo: '{}' }) });
      },
    };
  },
};

for (const [name, account] of Object.entries(ALL)) {
  Deno.test({
    name: `${name}: an order waiting for its line as the kill switch is pressed goes only if it closes`,
    sanitizeOps: false,
    sanitizeResources: false,
    fn: async () => {
      for (const reduceOnly of [false, true]) {
        const { c, went, wait } = account();
        let up = () => {};
        const open = new Promise<void>((done) => (up = done));
        if (onCore(name)) {
          const act = c.act.bind(c);
          c.act = (a: any) => (a.do === 'ready' ? void open.then(() => act(a)) : act(a));
        } else wait(open);
        const order: OrderRequest = { coin: 'BTC', buy: true, size: 0.01, kind: 'limit', price: 44_000, reduceOnly, guards: DEFAULT_GUARDS };
        const asked = c.place(order);
        await new Promise((done) => setTimeout(done, 5));
        const off = c.flatten(null, DEFAULT_GUARDS);
        await new Promise((done) => setTimeout(done, 5));
        up();
        const no = await asked;
        if (!reduceOnly) assertMatch(String(no), /kill switch was pressed/);
        // Signed for Lighter's TypeScript is not sent: there the answer alone says it.
        if (name !== 'lighter' || onCore(name)) assertEquals(went(), reduceOnly);
        else if (reduceOnly) assertEquals(/kill switch/.test(String(no)), false);
        await off;
      }
    },
  });
}
