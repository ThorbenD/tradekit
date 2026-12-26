/**
 * An account on Bitget for the tests, logged in on a line and with REST that a
 * test answers: the TypeScript one, or the order core's (`onCore`), driven the
 * same way.
 */
import { AccountConn, coreVenue, onCore } from '../core/checks.ts';
import type { AccountRef, AccountState } from '../protocol.ts';
import { BitgetConn } from './bitget.ts';

const BTC = { coin: 'BTC', symbol: 'BTCUSDT', szDecimals: 4, pxDecimals: 1, maxLeverage: 100, minUsd: 5, tick: 0.1, step: 0.0001, minQty: 0.0001 };
const BTC_USDC = { ...BTC, coin: 'BTC-USDC', symbol: 'BTCPERP', maxLeverage: 125 };
const PRICE = { bid: 45_000, ask: 45_000.1 };
export const REF = { id: 'acct', venue: 'bitget', network: 'testnet', owner: '', label: 'Bitget 1', mode: 'trade', agent: 'key' } as unknown as AccountRef;

/** A market as Bitget lists it. */
const listed = (m: typeof BTC) => ({ symbol: m.symbol, baseCoin: 'BTC', quoteCoin: m.coin.includes('USDC') ? 'USDC' : 'USDT', status: 'online', type: 'perpetual', pricePrecision: `${m.pxDecimals}`, quantityPrecision: `${m.szDecimals}`, priceMultiplier: `${m.tick}`, quantityMultiplier: `${m.step}`, minOrderQty: `${m.minQty}`, minOrderAmount: `${m.minUsd}`, maxLeverage: `${m.maxLeverage}` });

type Rest = (method: string, path: string, params: any) => Promise<{ error: string | null; data: any }>;
export interface Rig {
  c: any;
  /** What went over its line, and to REST. */
  sent: any[];
  rest: { method: string; path: string; params: any }[];
  state: () => AccountState;
  /** The next close finds the book with no more than this. */
  thin: (size: number) => void;
  /** BTC's mark price moves. */
  mark: (price: number) => void;
}

/** The core's account with its line and REST in a test's hands. */
class Core extends AccountConn {
  answer!: (m: any) => any;
  sent!: any[];
  /** Taken away, REST goes the way it does in the app. */
  rest?: Rest;

  override act(a: any): void {
    const reply = (ok: boolean, text: string) => this.core.reply(a.id, ok, 0, text);
    if (a.do === 'lines' || a.do === 'tell') return;
    if (a.do === 'ready') return reply(true, '');
    if (a.do === 'ask') {
      const m = JSON.parse(this.hub.own.frame('1', a.op, a.text, () => 0, this.creds) as string);
      this.sent.push(m);
      return queueMicrotask(() => reply(true, JSON.stringify(this.answer(m))));
    }
    if (a.do !== 'rest' || !this.rest) return super.act(a);
    const params = a.method === 'POST' ? JSON.parse(a.body) : Object.fromEntries(new URLSearchParams(a.query));
    // The size of a page is no matter of a test's.
    delete params.limit;
    void this.rest(a.method, a.path, params).then((r) => reply(r.error === null, r.error ?? JSON.stringify({ code: '00000', data: r.data })));
  }
  onMessage = (m: unknown) => this.line(0).hear(JSON.stringify(m));
  /** Its settings are read as its line comes up, and so where a test asks for them. */
  override snapshot = (all: boolean, settings = all) => (settings && this.poke('set', false), this.do('snapshot'));
  readHeld = () => this.do('readAccount');
  readUsdc = () => this.do('readAccount');
  /** When the stream last told of its positions. */
  set heldAt(at: number) {
    this.poke('toldAt', at);
  }
}

export function bitget(answer: (m: any) => any = (m) => ({ event: 'trade', id: m.id, code: '0', args: m.args.map(() => ({ code: '0' })) }), usdc = false): Rig {
  const sent: any[] = [];
  const rest: Rig['rest'] = [];
  let book = Infinity;
  /** Its answer; a position closed at the market is gone a moment after, or what the book had too little for is left. */
  const answers = (m: any) => {
    const said = answer(m);
    const o = m.args[0];
    const p = m.topic === 'place-order' && o.orderType === 'market' && o.symbol === 'BTCUSDT' && said.event === 'trade' ? c.state.positions.find((p: any) => p.coin === 'BTC' && p.size > 0 !== (o.side === 'buy')) : null;
    if (!p || (o.posSide && o.posSide !== (p.size > 0 ? 'long' : 'short'))) return said;
    const rest = Math.max(0, +(Math.abs(p.size) - Math.min(Number(o.qty), book)).toFixed(8));
    book = Infinity;
    setTimeout(() => c.onMessage({ action: 'update', arg: { topic: 'position' }, data: [{ symbol: 'BTCUSDT', posSide: p.size > 0 ? 'long' : 'short', holdMode: o.posSide ? 'hedge_mode' : 'one_way_mode', size: String(rest), avgPrice: '45000', markPrice: '45000', marginMode: 'crossed', ...(rest ? {} : { positionStatus: 'ended' }) }] }));
    return said;
  };
  let c: any;
  const env = { say() {}, secret: async () => new TextEncoder().encode('{"k":"k","s":"s","p":"p"}'), activity: () => () => {}, auth: () => ({}) };
  const markets = usdc ? [BTC, BTC_USDC] : [BTC];
  const books = Object.fromEntries(markets.map((m) => [m.coin, PRICE]));
  const none: Rest = async (method, path, params) => (rest.push({ method, path, params }), { error: null, data: { list: [] } });
  if (onCore('bitget')) {
    const { hub, conn } = coreVenue('bitget', 'testnet', env, markets.map(listed), [], REF, Core);
    c = Object.assign(conn(), { answer: answers, sent, rest: none });
    hub.books = books;
    hub.add(c);
    c.poke('live', [true]);
    if (!usdc) c.poke('usdcUnread', false);
    c.loaded = true;
    return { c, sent, rest, state: () => c.state, thin: (size) => (book = size), mark: (price) => hub.mark({ coin: 'BTC' }, price) };
  }
  const hub = { env, network: 'testnet', books, marks: {} as Record<string, number>, byCoin: new Map(markets.map((m) => [m.coin, m])), bySymbol: new Map(markets.map((m) => [m.symbol, m])), best: async () => PRICE, ...(usdc ? { usdc: 'there' } : {}) };
  c = new BitgetConn(REF, hub as never);
  c.stopped = false;
  c.ws = {
    readyState: WebSocket.OPEN,
    send(s: string) {
      const m = JSON.parse(s);
      sent.push(m);
      queueMicrotask(() => c.onMessage(answers(m)));
    },
  };
  c.readyNow();
  c.rest = none;
  return { c, sent, rest, state: () => c.state, thin: (size) => (book = size), mark: (price) => ((hub.marks = { BTC: price }), c.priced()) };
}
