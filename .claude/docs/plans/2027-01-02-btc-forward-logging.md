# BTC Three Drives forward logging

Spec: `.claude/docs/specs/2027-01-02-btc-intraday-study-design.md` (section "Forward check"). Branch `ThorbenD/btc-intraday-study` from `origin/main` (`6379502c`).

## Goal

From the next release on, the server records every Three Drives turn on Binance BTCUSDT perpetual 15m and 1h bars, under the unchanged `drives.rs` rules, with the outcome of the product plan M0 and the pre-registered variants V1–V3 and F1, and the filter states F2 and F3. Nothing is shown in the interface; the record is read from the database.

## Constraints

- Keep server changes small for the rebase onto the synced main: one new module `bins/server/src/drives_forward.rs`, one `mod` line and one `start` call in `main.rs`. Do not touch `drives.rs`, `signals.rs`, `api.rs`, `web/`.
- No migration: the fork sync brings V78–V84, so a new migration number would collide. The module creates its own table with `CREATE TABLE IF NOT EXISTS` on start, as the fork's recorders do (`cvd.rs`, `basis.rs`).
- No new dependencies; no change to web bundle sizes.

## Design

- **Loop:** one task. Every minute it checks, per frame (15m, 1h), whether a new bar has settled (close + 60 s). If so it reads the last 1000 closed perp bars with taker buy volume (Binance REST, as `signals.rs` does) and replays `drives::history` for both sides with `Rules::FOUR_HOURS`, the rules the study used.
- **Signals:** each turn (scan bar `t`, third drive `z`, second drive `b`) gives entry = close of `t`, levels = `drives::levels` (FibAtr: TP 38.2/61.8/100 % of the third push, SL 1.5 ATR past the extreme). A turn whose TP1 is already behind the entry is recorded with `passed = true` and no outcomes, as the study excluded it. Key: (frame, side, third drive time). Insert with `ON CONFLICT DO NOTHING`; `logged_at` tells forward rows from the first backfill.
- **Filters:** F2 = a confirmed WaveTrend divergence (port of `wavetrendmtf.frost` `divSide`) on a bar in [z, t]. F3 = OI change (Binance `openInterestHist` 5m) from the close of the third push's start `p` to the close of `z` ≥ +0.3 % and spot taker imbalance (Binance spot klines of the frame) over p..z against the push. F3 is stored with its two inputs; it is null where the OI history (30 days) does not reach back.
- **Outcomes:** on 5m perp bars from the entry, stop first in a 5m bar reaching both, break-even from the next 5m bar, time exit at the last close of the horizon. M0 (partials 50/25/25, BE after TP1, 24 bars), V1 (1 R, 24 bars), V2 (2 R, BE at +1 R, 48 bars), V3 (TP3, BE at TP2, 48 bars), F1 (WaveTrend trigger entry within t..t+6, then V1, the management chosen on the development period for both frames). Stored as JSONB per variant: result, entry, entry time, exit parts (share, price, time, kind), gross R. A row is `done` once every variant is closed. Net R after fees, slippage and funding is computed offline with the study's cost model (`forward_eval.py`).
- **Table `drives_forward`:** frame, side, third_at, turn_at, entry_at, entry, extreme, pullback, atr, score, tp1–tp3, sl, passed, f2, f3, f3_oi, f3_imb, outcomes JSONB, done, logged_at, updated_at. Primary key (frame, side, third_at).

## Steps (TDD)

1. Pure functions with unit tests first: `wavetrend`, `divergences`, `play` (single target with optional break-even, and the M0 partial plan), `f1_entry`, `third_push` + `f3_state`, `signals` (turns from bars via `drives::history`). Cross-check against the study script on a fixed bar sequence where practical (same results for a synthetic path).
2. DB layer: table SQL, insert, pending rows, outcome update. Test against a throwaway Postgres database (a copy, never the Pi) with the SQL run for real.
3. Loop and HTTP fetches; `start` call in `main.rs`.
4. Gates: `cargo fmt --check`, `cargo clippy` for the server, `cargo test -p tradoor-server` (the module's tests plus the whole suite), and the project's CONTRIBUTING checks that touch the server. Web untouched, so the size budgets are unaffected (checked by diff).
5. Offline evaluation script `.claude/sdd/btc-study2/scripts/forward_eval.py`: reads a `psql \copy` JSON export, applies the study's costs and funding, prints the study's tables for the forward rows.

## Not in scope

UI display, Telegram, an API endpoint (can be added later if reading via `psql` is too awkward), other coins.
