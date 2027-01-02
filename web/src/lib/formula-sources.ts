// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * The built-in indicators written as formulas (crates/frost-script/sources, which
 * the formula crate's tests hold to the indicators' own numbers), and the new
 * formula's first text. Loaded with the editor and the settings dialog alone.
 */
import type { CommunityScript } from './api';
import atr from '../../../crates/frost-script/sources/atr.frost?raw';
import avwap from '../../../crates/frost-script/sources/avwap.frost?raw';
import bb from '../../../crates/frost-script/sources/bb.frost?raw';
import cvd from '../../../crates/frost-script/sources/cvd.frost?raw';
import ema from '../../../crates/frost-script/sources/ema.frost?raw';
import emacross from '../../../crates/frost-script/sources/emacross.frost?raw';
import flowmarks from '../../../crates/frost-script/sources/flowmarks.frost?raw';
import fvg from '../../../crates/frost-script/sources/fvg.frost?raw';
import orderblocks from '../../../crates/frost-script/sources/orderblocks.frost?raw';
import aggregatedfunding from '../../../crates/frost-script/sources/aggregatedfunding.frost?raw';
import longshortratio from '../../../crates/frost-script/sources/longshortratio.frost?raw';
import aggregatedliquidations from '../../../crates/frost-script/sources/aggregatedliquidations.frost?raw';
import aggregatedvolume from '../../../crates/frost-script/sources/aggregatedvolume.frost?raw';
import velovolume from '../../../crates/frost-script/sources/velovolume.frost?raw';
import velofunding from '../../../crates/frost-script/sources/velofunding.frost?raw';
import velopremium from '../../../crates/frost-script/sources/velopremium.frost?raw';
import htflevels from '../../../crates/frost-script/sources/htflevels.frost?raw';
import marketstate from '../../../crates/frost-script/sources/marketstate.frost?raw';
import spotperpbalance from '../../../crates/frost-script/sources/spotperpbalance.frost?raw';
import cvdsplit from '../../../crates/frost-script/sources/cvdsplit.frost?raw';
import volbasis from '../../../crates/frost-script/sources/volbasis.frost?raw';
import veloliquidations from '../../../crates/frost-script/sources/veloliquidations.frost?raw';
import wavetrendmtf from '../../../crates/frost-script/sources/wavetrendmtf.frost?raw';
import coinbasepremium from '../../../crates/frost-script/sources/coinbasepremium.frost?raw';
import fedspread from '../../../crates/frost-script/sources/fedspread.frost?raw';
import cvdaggregated from '../../../crates/frost-script/sources/cvdaggregated.frost?raw';
import cvdbysize from '../../../crates/frost-script/sources/cvdbysize.frost?raw';
import ichimoku from '../../../crates/frost-script/sources/ichimoku.frost?raw';
import keltner from '../../../crates/frost-script/sources/keltner.frost?raw';
import keylevels from '../../../crates/frost-script/sources/keylevels.frost?raw';
import macd from '../../../crates/frost-script/sources/macd.frost?raw';
import moon from '../../../crates/frost-script/sources/moon.frost?raw';
import obdepth from '../../../crates/frost-script/sources/obdepth.frost?raw';
import obv from '../../../crates/frost-script/sources/obv.frost?raw';
import anchorlevels from '../../../crates/frost-script/sources/anchorlevels.frost?raw';
import pvsra from '../../../crates/frost-script/sources/pvsra.frost?raw';
import ribbon from '../../../crates/frost-script/sources/ribbon.frost?raw';
import rsi from '../../../crates/frost-script/sources/rsi.frost?raw';
import sessions from '../../../crates/frost-script/sources/sessions.frost?raw';
import sma from '../../../crates/frost-script/sources/sma.frost?raw';
import spaghetti from '../../../crates/frost-script/sources/spaghetti.frost?raw';
import smacross from '../../../crates/frost-script/sources/smacross.frost?raw';
import stochrsi from '../../../crates/frost-script/sources/stochrsi.frost?raw';
import supertrend from '../../../crates/frost-script/sources/supertrend.frost?raw';
import swingmap from '../../../crates/frost-script/sources/swingmap.frost?raw';
import volume from '../../../crates/frost-script/sources/volume.frost?raw';
import volumedelta from '../../../crates/frost-script/sources/volumedelta.frost?raw';
import vwap from '../../../crates/frost-script/sources/vwap.frost?raw';

/** The built-in indicators' workings, by study kind or layer, as scripts: what their Source tab shows. */
export const SOURCES: Record<string, { name: string; source: string }> = {
  ribbon: { name: 'EMA 12/25 Ribbon', source: ribbon },
  volume: { name: 'Volume', source: volume },
  sma: { name: 'Simple Moving Average', source: sma },
  ema: { name: 'Exponential Moving Average', source: ema },
  bb: { name: 'Bollinger Bands', source: bb },
  keltner: { name: 'Keltner Channels', source: keltner },
  supertrend: { name: 'SuperTrend', source: supertrend },
  ichimoku: { name: 'Ichimoku Cloud', source: ichimoku },
  rsi: { name: 'Relative Strength Index', source: rsi },
  stochrsi: { name: 'Stochastic RSI', source: stochrsi },
  macd: { name: 'MACD', source: macd },
  atr: { name: 'Average True Range', source: atr },
  volumedelta: { name: 'Volume Delta', source: volumedelta },
  cvd: { name: 'Cumulative Volume Delta', source: cvd },
  vwap: { name: 'VWAP', source: vwap },
  avwap: { name: 'Anchored VWAP', source: avwap },
  keylevels: { name: 'Historical Key Levels', source: keylevels },
  swingmap: { name: 'Swing Structure Map', source: swingmap },
  sessions: { name: 'Trading Sessions', source: sessions },
  moon: { name: 'Moon Phases', source: moon },
  flow: { name: 'Net Taker Flow per Candle', source: flowmarks },
};

/**
 * tradoor's own scripts the picker offers beside the built-in indicators, by id
 * (an id with a dot is never one the server gives): what the picker lists, and their text.
 */
export const BUILT_IN: Record<string, { name: string; about: string; keywords: string; where: string }> = {
  'tradoor.spaghetti': {
    name: 'Spaghetti Chart',
    where: 'own pane',
    about: 'Up to 150 coins at once, a line each on one scale of per cent, from the first bar on screen or the day’s, week’s or month’s start: the busiest perpetuals, your watchlist, or coins you pick, each in a colour of its own, and BTC always among them. The strongest and the weakest are named; point at a line to pick it out. A Frost Script: its lines are compare("top 100").',
    keywords: 'spaghetti compare comparison coins percent performance relative strength strongest weakest overlay basket alts altcoins top 50 100 150 watchlist sector leaders laggards frost script',
  },
  'tradoor.cvdaggregated': {
    name: 'CVD Aggregated',
    where: 'under candles',
    about: 'One coin’s cumulative volume delta on each exchange you tick, a line each, and their total, under the candles or in its own pane: perpetuals, spot or both, in coins or dollars. A Frost Script: its source shows how to read any market with cvd("bybit-perp").',
    keywords: 'cvd cumulative volume delta exchanges aggregate aggregated combined multi exchange screener perp spot binance bybit okx coinbase frost script',
  },
  'tradoor.wavetrendmtf': {
    name: 'WaveTrend MTF',
    where: 'own pane',
    about: 'A WaveTrend momentum oscillator with a smoothed Money Flow Index area and dots where the wave turns in an extreme zone. Oscillator lines join divergence pivots on the chart’s timeframe. A rail marker such as ◆ 1d shows when a daily divergence was confirmed. The optional spot-against-perpetual line shows the difference in the share of Binance volume bought at market, in percentage points. The larger dots, divergence stars and optional panel’s Day and Swing calls use TradeKit’s own rules. These signals have not been tested for profit. A Frost Script: its source shows how to read other timeframes with timeframe("4h", …).',
    keywords: 'wavetrend wave trend oscillator momentum money flow mfi divergence multi timeframe mtf cipher market overbought oversold frost script',
  },
  'tradoor.cvdbysize': {
    name: 'CVD by Trade Size',
    where: 'own pane',
    about: 'Who is buying, the many with a little or the few with a lot: the cumulative volume delta of small market orders and of large ones, a line each, from the sizes you set, or each bar’s delta. Each against its own average volume, or in dollars or coins, on Binance, Bybit and Bitget. Recorded by the TradeKit server every minute for BTC, ETH, SOL and XAU. A Frost Script: delta("trades-100k-max").',
    keywords: 'cvd cumulative volume delta trade size order size large small whales retail big trades block orderflow filter dollars binance bybit bitget frost script',
  },
  'tradoor.aggregatedvolume': {
    name: 'Aggregated Volume',
    where: 'own pane',
    about: 'One coin’s volume on each exchange you tick, added up into one bar: perpetuals, spot or both, in coins or dollars, green where buyers took more across them and red where sellers did. A Frost Script: each exchange is volume("bybit-perp").',
    keywords: 'aggregated volume exchanges combined total multi exchange perp spot coins dollars binance bybit okx coinbase frost script',
  },
  'tradoor.velovolume': {
    name: 'Velo · Aggregated Volume',
    where: 'own pane',
    about: 'Perpetuals on the right scale, spot on the left. Volume per bar totals eight perpetuals and four spot markets in dollars or coins. Cumulative Delta sums recorded taker buys less sells in dollars on five perpetuals and four spot markets, starting at the first available bar in the loaded history. The three inverse perps are available for volume per bar. Only for coins recorded by the server (TRADOOR_OPEN_INTEREST).',
    keywords: 'velo aggregated volume spot volume perp perpetual cvd cumulative delta exchanges combined total dollars coins binance bybit okx deribit hyperliquid coinbase frost script',
  },
  'tradoor.velofunding': {
    name: 'Velo · Aggregated Funding',
    where: 'own pane',
    about: 'Velo’s Aggregated Funding: the running funding rate on Velo’s eight perpetuals, weighted by open interest or all alike, in percent per hour, eight hours, a day or a year, each bar’s close or average. Kept per venue by the TradeKit server and put together there; a bar missing a venue that lists the coin is drawn faint. Only for the coins the server is set to record (TRADOOR_OPEN_INTEREST): empty for others. A Frost Script: close("funding@binance-usdt,okx-usd~oi").',
    keywords: 'velo aggregated funding rate perpetual open interest weighted oi 1h 8h hourly yearly longs shorts pay exchanges frost script',
  },
  'tradoor.htflevels': {
    name: 'HTF Levels',
    where: 'on price',
    about: 'The previous day’s and week’s high and low, and the day’s, week’s and month’s opens: only the current ones, each from where its period began, named at the right. UTC days, weeks from Monday. A Frost Script.',
    keywords: 'htf previous day week high low pdh pdl pwh pwl daily weekly monthly open key levels frost script',
  },
  'tradoor.cvdsplit': {
    name: 'CVD Split',
    where: 'own pane',
    about: 'Spot and perpetual cumulative volume delta as two lines: what the takers bought less what they sold, in dollars, on Velo’s five linear perpetuals and on Binance, Coinbase, Bybit and OKX spot, added up from a reset (none, each UTC day or each week). Read the direction of each line. Spot/Perp-Balance compares both sides relative to turnover. Kept by the TradeKit server a minute at a time from the trades it counts for the Flow panel: empty before it began, the start named. Only for the coins the server is set to record (TRADOOR_OPEN_INTEREST). A Frost Script: volume("cvd@binance-spot,okx-spot").',
    keywords: 'cvd cumulative volume delta spot perp perpetual split taker buy sell aggression flow velo binance coinbase bybit okx frost script',
  },
  'tradoor.marketstate': {
    name: 'Market State',
    where: 'on price',
    about: 'Trend and volatility compression, price against the last value area, the last WaveTrend dot, and the flow driver. Driver compares each side’s taker delta as a share of its own volume. Short squeeze and Long squeeze mark falling open interest with perpetual takers moving with price. The driver requires at least 75% coverage and ignores small moves and imbalances. Spot against move marks spot takers trading against the price change. Funding and premium flag crowded positioning.',
    keywords: 'market state regime trend range squeeze zone value area timing wavetrend driver leverage crowded funding premium open interest board frost script',
  },
  'tradoor.spotperpbalance': {
    name: 'Spot/Perp-Balance',
    where: 'own pane',
    about: 'Each line shows taker delta as a percentage of that side’s recorded dollar volume over four hours by default. The columns show spot minus perpetual balance in percentage points. Positive lines mean net buying. Each line needs trades on at least 75% of the bars. In Flow-Check, first check if falling OI and liquidations show a squeeze still running. Once price forms a range, look for rising OI with spot selling into it. For a short after a rise, wait for a 15m close below the range low. WaveTrend is a timing aid.',
    keywords: 'spot perpetual perp balance imbalance taker buying selling delta normalized volume cvd flow check',
  },
  'tradoor.volbasis': {
    name: 'DVOL · Basis',
    where: 'own pane',
    about: 'Deribit DVOL (BTC and ETH) on the left. BTC front-quarter basis in percent per year on the right, weighted by the venues’ USD open interest. History uses OKX mark closes or Binance futures closes.',
    keywords: 'dvol implied volatility annualised quarterly futures basis deribit binance okx',
  },
  'tradoor.velopremium': {
    name: 'Velo · Aggregated Premium',
    where: 'own pane',
    about: 'Velo’s Aggregated Premium: how far Velo’s eight perpetuals trade above or below their index, in percent or dollars, all alike or weighted by open interest, each bar’s average or close, over an MA window. Kept per venue by the TradeKit server from mark and index prices; a bar missing a venue that lists the coin is drawn faint. Only for the coins the server is set to record (TRADOOR_OPEN_INTEREST): empty for others. A Frost Script: close("premium@binance-usdt,okx-usd~avg").',
    keywords: 'velo aggregated premium basis mark index price perpetual perp discount contango backwardation exchanges frost script',
  },
  'tradoor.veloliquidations': {
    name: 'Velo · Aggregated Liquidations',
    where: 'own pane',
    about: 'Velo’s Aggregated Liquidations: positions closed out each bar, shorts above the line and longs below, in coins or dollars. Kept by the TradeKit server per venue for the coins it follows (Binance, Bybit and OKX in USDT and coin-margined, Deribit, Hyperliquid), from the day it began. A Frost Script: volume("liquidations@binance-usdt,okx-usd").',
    keywords: 'velo aggregated liquidations liqs rekt long short squeeze forced exchanges combined coins dollars frost script',
  },
  'tradoor.aggregatedliquidations': {
    name: 'Aggregated Liquidations',
    where: 'own pane',
    about: 'Positions closed out on every perpetual exchange, added up each bar: shorts above the line, longs below, in dollars or coins, or netted. Kept by the TradeKit server for the coins it follows, from the day it began. A Frost Script: volume("liquidations-usd").',
    keywords: 'aggregated liquidations liqs rekt long short squeeze forced exchanges combined dollars coins frost script',
  },
  'tradoor.aggregatedfunding': {
    name: 'Aggregated Funding',
    where: 'own pane',
    about: 'One coin’s funding rate on Binance, Bybit, OKX, Deribit and Hyperliquid, each weighted by its open interest, in percent per eight hours or any hours you set: each bar’s average or its close. Recorded by the TradeKit server. A Frost Script: close("funding").',
    keywords: 'aggregated funding rate perpetual open interest weighted oi 8h hours average longs shorts pay exchanges frost script',
  },
  'tradoor.longshortratio': {
    name: 'Long/Short Ratio',
    where: 'own pane',
    about: 'Accounts long over accounts short on Binance, Bybit and OKX perpetuals, averaged or one exchange, or the share long in percent. Recorded by the TradeKit server every five minutes and kept from the day it began. A Frost Script: close("longshort").',
    keywords: 'long short ratio accounts positioning sentiment crowd longs shorts binance bybit okx frost script',
  },
  'tradoor.obdepth': {
    name: 'OB Depth',
    where: 'own pane',
    about: 'How the order book leans: dollars bid less dollars asked within 1%, 2.5% or 5% of the price, over the two together, on up to 12 exchanges added up. Add it once for each depth. Recorded by the TradeKit server every minute for BTC, ETH and SOL, from the day it began. A Frost Script: close("depth-1").',
    keywords: 'ob depth order book orderbook imbalance delta skew bids asks liquidity resting walls exchanges aggregated binance okx coinbase kraken hyperliquid frost script',
  },
  'tradoor.coinbasepremium': {
    name: 'Coinbase Premium',
    where: 'own pane',
    about: 'How far Coinbase’s dollar price sits above or below Binance’s tether price, in percent, each bar: buyers in the United States paying up, or selling harder. A Frost Script: close("coinbase-spot@USD") against close("binance-spot").',
    keywords: 'coinbase premium index gap spread usd usdt us demand binance frost script',
  },
  'tradoor.fedspread': {
    name: 'Fed Target less 2Y Yield',
    where: 'own pane',
    about: 'The upper limit of the Fed’s target range less the two-year Treasury yield, in percentage points, with a zero line: FRED’s DFEDTARU against TradingView’s TVC:US02Y. Above zero the market has priced rate cuts in. The daily closes of the New York Fed and the Treasury, so on daily and longer charts. A Frost Script: close("index:DFEDTARU") less close("index:US02Y").',
    keywords: 'fed target rate federal funds dfedtaru 2 year yield us02y treasury spread cuts priced bottom macro fred frost script',
  },
  'tradoor.flowmarks': {
    name: 'Net Taker Flow per Candle',
    where: 'on candles',
    about: 'Bars whose net taker flow, in dollars or coins, ran past a size, marked where they closed with how much it was, the dot larger each time the flow doubles it: from each bar’s own buyers, so as far back as the chart goes, on any market. A Frost Script to copy and change: add another exchange’s flow with delta("bybit-perp").',
    keywords: 'flow net taker marks delta buyers sellers orderflow aggressor big minute dots frost script',
  },
  'tradoor.fvg': {
    name: 'FVG Order Blocks',
    where: 'on candles',
    about: 'Fair value gaps, three bars whose first and third never traded at the same price, shaded with their size in percent, and the block each starts: one ATR deep on its far side, carried right until a close goes through it, the latest few each way. A Frost Script: each new gap is an alert(…).',
    keywords: 'fvg fair value gap imbalance order block ob smart money smc ict zone supply demand liquidity void frost script',
  },
  'tradoor.orderblocks': {
    name: 'Order Blocks',
    where: 'on candles',
    about: 'Demand and supply zones from the last opposing candle before a confirmed break of structure on 15m, 1h, 4h and 1D. A dashed line marks each origin’s Point of Control. The ≈ symbol marks an estimate from one-minute candles. Optional RSI divergence marks show where a confirmed divergence meets a zone.',
    keywords: 'order blocks ob demand supply structure bos poc point of control divergence rsi multi timeframe mtf',
  },
  'tradoor.anchorlevels': {
    name: 'Anchor Levels',
    where: 'on candles',
    about: 'Volume-weighted average prices of the day, week and month, from the all-time high and low and from the latest swings; Fib retracements, EMAs, fair value gaps and the daily open on the candles, and the cumulative volume delta in a strip at their foot. A Frost Script.',
    keywords: 'anchor levels vwap anchored swing all time high low fib fibonacci ema fair value gap fvg daily open cvd cumulative volume delta frost script',
  },
  'tradoor.pvsra': {
    name: 'PVSRA',
    where: 'on candles',
    about: 'Candles coloured by how unusual their volume was, the unusual ones left as zones until price comes back through them; daily open, yesterday and last week, floor pivots and M levels, ADR and its relatives, Psy and the weekly interest level, market sessions, and EMAs of this chart and a longer timeframe. A Frost Script: vector candles, ADR and WIL breaks are alerts.',
    keywords: 'pvsra vector candles climax volume spread analysis vsa zone imbalance daily open yesterday last week adr awr amr pivot m levels psy wil weekly interest level session london new york tokyo ema frost script',
  },
  'tradoor.emacross': {
    name: 'EMA Cross',
    where: 'on candles',
    about: 'A fast and a slow EMA, 9 and 21 to start with, an Up mark where the fast one goes above and Down where it goes below. Each cross is an alert(…), so it can be an alert of its own: Alerts, Script. A Frost Script, its whole source in the editor.',
    keywords: 'ema cross crossover crossunder exponential moving average fast slow 9 21 golden death signal alert frost script',
  },
  'tradoor.smacross': {
    name: 'SMA Cross',
    where: 'on candles',
    about: 'A fast and a slow SMA, 50 and 200 to start with, Golden where the fast one goes above and Death where it goes below. Each cross is an alert(…), so it can be an alert of its own: Alerts, Script. A Frost Script, its whole source in the editor.',
    keywords: 'sma cross crossover crossunder simple moving average fast slow 50 200 golden cross death cross signal alert frost script',
  },
  'tradoor.obv': {
    name: 'On-Balance Volume',
    where: 'own pane',
    about: 'A bar’s volume added when it closes up and taken away when it closes down, kept as a running total, with an SMA or EMA of it: in coins or dollars. A Frost Script.',
    keywords: 'obv on balance volume flow accumulation distribution frost script',
  },
};

export const SCRIPTS: Record<string, string> = { 'tradoor.spaghetti': spaghetti, 'tradoor.obdepth': obdepth, 'tradoor.cvdaggregated': cvdaggregated, 'tradoor.wavetrendmtf': wavetrendmtf, 'tradoor.aggregatedvolume': aggregatedvolume, 'tradoor.velovolume': velovolume, 'tradoor.velofunding': velofunding, 'tradoor.velopremium': velopremium, 'tradoor.htflevels': htflevels, 'tradoor.marketstate': marketstate, 'tradoor.spotperpbalance': spotperpbalance, 'tradoor.cvdbysize': cvdbysize, 'tradoor.cvdsplit': cvdsplit, 'tradoor.volbasis': volbasis, 'tradoor.veloliquidations': veloliquidations, 'tradoor.aggregatedliquidations': aggregatedliquidations, 'tradoor.aggregatedfunding': aggregatedfunding, 'tradoor.longshortratio': longshortratio, 'tradoor.coinbasepremium': coinbasepremium, 'tradoor.fedspread': fedspread, 'tradoor.flowmarks': flowmarks, 'tradoor.fvg': fvg, 'tradoor.orderblocks': orderblocks, 'tradoor.anchorlevels': anchorlevels, 'tradoor.pvsra': pvsra, 'tradoor.obv': obv, 'tradoor.emacross': emacross, 'tradoor.smacross': smacross };

/** One of them, as the Community gives a script; not found, as it says so. */
export function builtIn(id: string): CommunityScript & { source: string } {
  const b = BUILT_IN[id];
  if (!b) throw Object.assign(new Error('no such script'), { status: 404 });
  return { id, name: b.name, source: SCRIPTS[id]!, about: b.about, preview: null, username: 'TradeKit', updated: 0, created: 0 };
}

/** The built-ins a script cannot be written for, and why: each reads what a script is not given. */
export const UNWRITTEN: Record<string, string> = {
  liquidations: 'It reads the liquidations the exchanges report as they happen. A script is given the chart’s candles alone.',
  vpvr: 'It reads the bars on screen, which change as you scroll and zoom. A script works out each bar from the bars before it.',
  oi: 'It is drawn by the chart itself, from the open interest the TradeKit server records. A script reads the same with close("oi"), or open, high and low of it; "oi:ETH" another coin’s.',
  vwaplevels: 'It reads hourly and daily bars the chart loads beside its own, back to the start of last year, so a minute chart has the year’s levels. A script is given the chart’s own bars alone.',
  liqmap: 'It reads the server’s estimate of where open positions would be liquidated, worked out from every exchange’s open interest. A script is given the candles alone.',
};

/** To start from in the editor: the built-ins, and tradoor's own scripts. */
export const EXAMPLES: { name: string; source: string }[] = [...Object.values(SOURCES), { name: 'Spaghetti Chart', source: spaghetti }, { name: 'OB Depth', source: obdepth }, { name: 'CVD Aggregated', source: cvdaggregated }, { name: 'CVD by Trade Size', source: cvdbysize }, { name: 'WaveTrend MTF', source: wavetrendmtf }, { name: 'Aggregated Volume', source: aggregatedvolume }, { name: 'Aggregated Liquidations', source: aggregatedliquidations }, { name: 'Aggregated Funding', source: aggregatedfunding }, { name: 'Long/Short Ratio', source: longshortratio }, { name: 'Coinbase Premium', source: coinbasepremium }, { name: 'Fed Target less 2Y Yield', source: fedspread }, { name: 'On-Balance Volume', source: obv }, { name: 'FVG Order Blocks', source: fvg }, { name: 'Anchor Levels', source: anchorlevels }, { name: 'PVSRA', source: pvsra }, { name: 'EMA Cross', source: emacross }, { name: 'SMA Cross', source: smacross }];

export const NEW_FORMULA = `// My indicator
// Lines that start with // are notes. Each line below is worked out on every bar.
input length = 20 min 2 max 500 "Length"
average = ema(close, length)
plot(average, "Average", blue)
mark(crossover(close, average), "Up", below, green)
`;

