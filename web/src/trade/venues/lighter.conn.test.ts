/// <reference lib="deno.ns" />
// Lighter's account side without a network: what a live account's lists carry that a testnet one's did not.
import { assertAlmostEquals, assertEquals } from 'jsr:@std/assert@1';
import { DEFAULT_GUARDS, type AccountRef } from '../protocol.ts';
import { LighterConn } from './lighter.ts';

const REF = { id: 'l', venue: 'lighter', network: 'mainnet', owner: '0xabc', label: 'L', mode: 'trade', agent: null, accountIndex: 7, apiKeyIndex: 128, validUntil: 0, created: 0 } as unknown as AccountRef;
const conn = () => {
  const c = new LighterConn(REF, { books: {}, byCoin: new Map([['BTC', { id: 1, coin: 'BTC' }]]), byId: new Map() } as never) as any;
  c.changed = () => {};
  return c;
};
const trade = (o: object) => ({ trade_id: 1, market_id: 1, market_symbol: 'BTC', size: '0.01', price: '45000', usd_amount: '450', ask_id: 1, bid_id: 2, ask_account_id: 9, bid_account_id: 7, is_maker_ask: true, timestamp: 1, ...o });

Deno.test('spot orders and trades are left out, by their name: the market number does not tell', () => {
  const c = conn();
  const o = (market_symbol: string, order_index: number, market_index: number) => ({ market_symbol, market_index, order_index, status: 'open', price: '1', remaining_base_amount: '1', initial_base_amount: '1' });
  c.readOrders({ 2048: [o('ETH/USDC', 1, 2048)], 16733: [o('NEW', 2, 16733)] }, true);
  assertEquals(c.state.orders.map((x: { coin: string }) => x.coin), ['NEW']);
  c.readAll({ trades: { 1: [trade({})], 2048: [trade({ trade_id: 2, market_symbol: 'ETH/USDC' })] } }, true);
  assertEquals(c.state.fills.map((f: { coin: string }) => f.coin), ['BTC']);
});

Deno.test("an order's number goes back to the last figure: past the thirtieth market it is longer than a number holds", async () => {
  const c = conn();
  c.market = () => ({ id: 110, coin: 'NVDA', sizeDec: 3, priceDec: 3 });
  const asked: Record<string, unknown>[] = [];
  c.send = async (_: string, make: (sign: (r: Record<string, unknown>) => Promise<object>) => Promise<object[]>) => (await make(async (r) => (asked.push(r), {})), null);
  // As it comes: the number, which reading it as JSON rounds, and the same in words.
  const row = (id: string) => JSON.parse(`{"market_symbol":"NVDA","market_index":110,"order_index":${id},"order_id":"${id}","status":"open","trigger_status":"na","price":"180.000","initial_base_amount":"1.000","remaining_base_amount":"1.000"}`);
  c.readOrders({ 110: [row('31243722692189773'), row('31243722692189774')] }, true);
  assertEquals(c.state.orders.length, 2);
  await c.cancel(c.state.orders);
  await c.move(c.state.orders[0], 181);
  assertEquals(asked.map((r) => r.index), ['31243722692189773', '31243722692189774', '31243722692189773']);
  // A fill is of the order it filled, whatever told of it first.
  c.readAll({ trades: { 110: [trade({ market_symbol: 'NVDA', bid_id: 31243722692189772, bid_id_str: '31243722692189773' })] } }, true);
  assertEquals(c.state.fills[0].oid, c.state.orders[0].oid);
});

Deno.test("a premium account's fee is counted, the taker's or the maker's; a standard one's is none", () => {
  const c = conn();
  assertAlmostEquals(c.readTrade(trade({ taker_fee: 280, maker_fee: 40 })).fee, 0.126);
  assertAlmostEquals(c.readTrade(trade({ taker_fee: 280, maker_fee: 40, is_maker_ask: false })).fee, 0.018);
  assertEquals(c.readTrade(trade({})).fee, 0);
});

Deno.test("more than fifty of an algo's orders are all cancelled, fifty a batch", async () => {
  const c = conn();
  const sizes: number[] = [];
  c.send = async (_: string, make: (sign: () => Promise<object>) => Promise<object[]>) => (sizes.push((await make(async () => ({}))).length), null);
  await c.childCancel(Array.from({ length: 120 }, (_, i) => ({ id: String(i), coin: 'BTC' })), null);
  assertEquals(sizes, [50, 50, 20]);
});

Deno.test('a close the book had too little for keeps the TP / SL on what is left, and says how much', async () => {
  for (const [left, said] of [[0.4, 'BTC: 0.4 still open, the book had too little near the price (its TP / SL are kept)'], [0, null]] as const) {
    const c = conn();
    c.hub.marketPrice = async () => 40_000;
    c.market = () => ({ id: 1, coin: 'BTC', sizeDec: 5, priceDec: 1 });
    c.state.positions = [{ coin: 'BTC', size: 1 }];
    c.state.orders = [{ coin: 'BTC', oid: 5, buy: false, reduceOnly: true, kind: 'Stop Market', trigger: 39_000 }];
    const sent: string[] = [];
    c.send = async (what: string) => (sent.push(what), (c.state.positions = left ? [{ coin: 'BTC', size: left }] : []), null);
    assertEquals(await c.flatten('BTC', DEFAULT_GUARDS), said);
    assertEquals(sent, left ? ['Close BTC at market'] : ['Close BTC at market', "Cancel BTC's TP / SL"]);
  }
});

Deno.test("an order that filled in part is moved whole: Lighter takes what has filled off the size a change names", async () => {
  const c = conn();
  c.market = () => ({ id: 1, coin: 'BTC', sizeDec: 5, priceDec: 1 });
  const asked: Record<string, unknown>[] = [];
  c.send = async (_: string, make: (sign: (r: Record<string, unknown>) => Promise<object>) => Promise<object[]>) => (await make(async (r) => (asked.push(r), {})), null);
  const row = (o: object) => ({ market_symbol: 'BTC', market_index: 1, status: 'open', trigger_status: 'na', price: '45000.0', initial_base_amount: '0.29000', remaining_base_amount: '0.10000', timestamp: 1, ...o });
  c.readOrders({ 1: [row({ order_index: 5, client_order_index: 77 }), row({ order_index: 6, type: 'stop-loss-limit', trigger_price: '45100.0' }), row({ order_index: 7, type: 'stop-loss', trigger_price: '45100.0', trigger_status: 'mark-price', status: 'pending', remaining_base_amount: '0.29000' })] }, true);
  const [plain, fired, stop] = c.state.orders;
  await c.move(plain, 45_010);
  // Drawn by the page before the last fill was told: the size is the order's own all the same.
  await c.move({ ...plain, size: 0.2 }, 45_010);
  await c.childMove({ id: '77', coin: 'BTC', buy: true, size: 0.1, price: 45_020, tif: 'Alo', reduceOnly: false }, null);
  assertEquals(asked.map((r) => r.base), [29_000, 29_000, 29_000]);
  // A stop that was triggered and rests: a change with a trigger in it would do nothing.
  assertEquals([fired.trigger, stop.trigger], [null, 45_100]);
  await c.move(fired, 45_030);
  await c.move(stop, 45_200);
  assertEquals(asked.slice(3).map((r) => [r.base, r.trigger]), [[29_000, 0], [29_000, 452_000]]);
});
