/** The exchanges the order core runs, as `venues/index.ts` loads them: each has a module of its own, fetched and compiled once. */
import binance from '../../wasm/order/order-binance.wasm?url';
import bingx from '../../wasm/order/order-bingx.wasm?url';
import bitget from '../../wasm/order/order-bitget.wasm?url';
import bitunix from '../../wasm/order/order-bitunix.wasm?url';
import bybit from '../../wasm/order/order-bybit.wasm?url';
import gate from '../../wasm/order/order-gate.wasm?url';
import hl from '../../wasm/order/order-hyperliquid.wasm?url';
import lt from '../../wasm/order/order-lighter.wasm?url';
import okx from '../../wasm/order/order-okx.wasm?url';
import type { VenueDeps, VenueModule } from '../venues/index';
import { BINANCE } from './binance';
import { BINGX } from './bingx';
import { BITGET } from './bitget';
import { BITUNIX } from './bitunix';
import { BYBIT } from './bybit';
import { GATE } from './gate';
import { CoreConn, CoreHub, type Exchange } from './hub';
import { hyperliquid } from './hyperliquid';
import { lighter } from './lighter';
import { compiled } from './module';
import { OKX } from './okx';

function on(url: string, own: (deps: VenueDeps) => Exchange): VenueModule {
  let module: Promise<WebAssembly.Module> | undefined;
  const load = () => (module ??= compiled(url).catch((e) => ((module = undefined), Promise.reject(e))));
  return { hub: (network, env, deps) => new CoreHub(own(deps), network, env, load), conn: (ref, hub) => new CoreConn(ref, hub as CoreHub) };
}

export const ON_CORE = { binance: on(binance, () => BINANCE), bingx: on(bingx, () => BINGX), bitget: on(bitget, () => BITGET), bitunix: on(bitunix, () => BITUNIX), bybit: on(bybit, () => BYBIT), gate: on(gate, () => GATE), hyperliquid: on(hl, (d) => hyperliquid(d.hlSigner)), lighter: on(lt, (d) => lighter(d.lighterSigner)), okx: on(okx, () => OKX) };
