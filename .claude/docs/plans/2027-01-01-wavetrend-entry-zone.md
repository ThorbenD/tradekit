# Entry zone for the Three-Drives setup: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Draw an entry window box (green at the ideal entry, yellow towards R:R 1:1 to TP2) and a live R:R number with an opened Three-Drives pattern.

**Architecture:** A pure module `web/src/lib/entry-zone.ts` works out the zone from the pattern, its levels and the chart's bars, and turns it into ordinary drawings (stacked `rect`s, a `trendline`, a `text`). `ChartPanel.tsx` fetches the pattern's bars with the existing `marketBars` call, feeds the zone into `patternParts` in place of the limit line, and adds the R:R text to the overlay only. No Rust, WASM or server change.

**Tech Stack:** TypeScript, Solid, Deno tests (`jsr:@std/assert@1`).

**Spec:** `.claude/docs/specs/2027-01-01-wavetrend-entry-zone-design.md`

## Global Constraints

- Colours: green `#089981` at the ideal edge, yellow `#ffc247` at the acceptable edge; grey `#787b86` for an R:R past the acceptable edge.
- Six bands, no borders; only the ideal edge has a thin line with a price label.
- Acceptable edge = midpoint of SL and TP2 (R:R 1:1 to TP2). No box when the ideal edge is already worse than it.
- Window: from the entry bar to `limit.until` (without a usable limit: entry + 12 bars of the pattern's timeframe), earlier at the close of the first later bar reaching TP1 or SL.
- R:R text `R:R 1.8` (one decimal, to TP2), only while the window is open; not saved by *Keep*.
- New files start with the licence notice (`./scripts/notices.sh`). English UI strings. No AI attribution anywhere.

## Review Focus

- A limit set on a different bar than the entry (`limit.setAt ≠ enteredAt`, or `limit.until` ≤ entry): the window must still run forward from the entry bar.
- A bull pattern: every comparison flips (the ideal is the lower price, SL below, TPs above).
- The live price already past TP1 or SL while no new bar has arrived: the window counts as ended and no number shows.
- A limit-only row (levels from `limit.levels`, no signal entry): its entry is the limit's fill, else its price.
- Bars not yet loaded (`marketBars` pending or failed): the box still draws from levels and time, without the early end.

---

### Task 1: Zone maths and drawings

**Files:**
- Create: `web/src/lib/entry-zone.ts`
- Test: `web/src/lib/entry-zone.test.ts`

**Interfaces:**
- Produces:
  - `type Side = 'bear' | 'bull'`
  - `interface Bars { time: ArrayLike<number>; high: ArrayLike<number>; low: ArrayLike<number>; barMs: number }`
  - `interface ZoneInput { side: Side; entry: number; enteredAt: number; levels: { tp: number[]; sl: number }; limit?: { price: number; until: number } | null; barMs: number; bars?: Bars | null }`
  - `interface EntryZone { side: Side; ideal: number; worst: number; from: number; until: number; ended: boolean; idealLabel: 'Limit' | 'Entry'; levels: { tp: number[]; sl: number } }` (`ended`: cut short by TP1/SL)
  - `entryZone(z: ZoneInput): EntryZone | null`
  - `riskReward(side: Side, price: number, levels: { tp: number[]; sl: number }): number | null` (to TP2; null when either side is ≤ 0)
  - `zoneParts(z: EntryZone): Part[]` — six `rect`s ideal→worst plus the ideal `trendline` labelled `idealLabel` with `priceLabels: true`
  - `rrPart(z: EntryZone, price: number | null, now: number): Part | null` — `text` at `{ time: z.until, price }`
  - `entryOf(p: { entry?: number | null; levels?: unknown; limit?: { price: number; entry?: number | null; levels?: unknown } | null }, touchPrice?: number): number | undefined`
  - `type Part = { kind: string; points: { time: number; price: number }[]; label: string | null; style: Style }` (`Style` from `./drawing-style`)

- [ ] **Step 1: Write the failing tests** (bear example: SL 113, TP 103/100/96, entry 104.5, limit 108 → ideal 108, worst 106.5; `H4 = 4 * 3_600_000`). Tests to write, each with its assertions:
  - `ideal and worst edges for a short` — above numbers, `idealLabel 'Limit'`, window `H4*10 → limit.until`.
  - `a long mirrors it` — bull: SL 87, TP 97/100/104, entry 95.5, limit 92 → ideal 92, worst 93.5, `'Limit'`.
  - `entry is the ideal when it beats the limit` — bear, limit 104, entry 108 → ideal 108, `'Entry'`.
  - `no box when even the ideal is worse than 1:1` — bear, entry 105, no limit, SL 113, TP2 100 → `null`.
  - `without a limit the window is twelve bars` — until = enteredAt + 12·barMs; also when `limit.until <= enteredAt`.
  - `the first later bar reaching TP1 or SL ends it at its close` — bars where bar 13 (time H4*13) has low 102.9 → `until H4*14`, `ended true`; a bar at `enteredAt` itself reaching TP1 does not count; SL via high ≥ 113 likewise; a bull side uses high ≥ TP1 / low ≤ SL.
  - `riskReward to TP2` — bear at 107: (107−100)/(113−107) = 1.1666…; at 113.5 → null; at 99 → null; bull mirror.
  - `zoneParts gives six borderless bands green to yellow and the ideal line` — 6 `rect`s tiling ideal→worst exactly (first top = ideal, last bottom = worst), `style.fill` of band 0 starts `#089981`, band 5 starts `#ffc247`, rect `style.color` alpha 00; last part `trendline` at ideal from `from` to `until`, label `Limit`.
  - `rrPart` — open window: `R:R 1.2`, textColor of the band price sits in; price beyond ideal → `#089981`; past worst → `#787b86`; `now >= until` → null; `ended` → null; `price null` → null; riskReward null → null; price already at or past TP1 (bear ≤ TP1, bull ≥ TP1) → null.
  - `entryOf` — signal entry wins; limit-only (no `levels`, `limit.levels`) → `limit.entry ?? limit.price`; a touch → `touchPrice`; none → undefined.

- [ ] **Step 2: Run them and see them fail**
Run: `cd web && deno test --quiet src/lib/entry-zone.test.ts`
Expected: FAIL, module not found.

- [ ] **Step 3: Implement `entry-zone.ts`** with the interfaces above. Band colour i of 6 is the linear RGB mix of green→yellow at i/5, fill alpha `29`; text colour is the unfaded mix at the band the price is in.

- [ ] **Step 4: Run the tests and see them pass** (same command, PASS).

- [ ] **Step 5: Commit** `git add web/src/lib/entry-zone.ts web/src/lib/entry-zone.test.ts && git commit -m "Work out the Three-Drives entry zone"`

### Task 2: Show it with the pattern

**Files:**
- Modify: `web/src/app/ui.ts` (`ShownPattern`: add `entry?: number`)
- Modify: `web/src/lib/patterns.ts` (`Openable.entry?: number | null`, `touchPattern` sets `entry: t.touchPrice`, `openPattern` sets `entry: entryOf(s)`)
- Modify: `web/src/panels/ChartPanel.tsx`

**Interfaces:**
- Consumes: `entryZone`, `zoneParts`, `rrPart`, `entryOf` from Task 1; `call('marketBars', { market, timeframe, bars })`.

- [ ] **Step 1:** In `ChartPanel.tsx`, a memo `zone` from `pattern()`: needs `levels`, `enteredAt`, `entry`; `barMs` from the pattern's timeframe (`4h` / `1d` / `1w`); bars from a `marketBars` fetch keyed on pattern and `status().bars`, enough to cover `enteredAt` to now (ignore a failed fetch: zone without bars).
- [ ] **Step 2:** `patternParts(p, zone)` draws `zoneParts(zone)` when there is a zone, else today's limit line; `keepPattern` passes the same zone.
- [ ] **Step 3:** The overlay list adds `rrPart(zone, price()?.price ?? null, Date.now())` after the pattern parts (not in `keepPattern`).
- [ ] **Step 4:** `cd web && deno task check && deno task test` green.
- [ ] **Step 5: Commit** `git commit -m "Draw the entry zone with a Signal panel pattern"`

### Task 3: Gates and visual check

- [ ] `cargo test --workspace --exclude tradoor-wasm --locked` green.
- [ ] `./scripts/build-wasm.sh`, then `cd web && deno task check && deno task test && deno task build && deno task size` green.
- [ ] Local preview in the Orca browser, desktop and phone width: a short and a long pattern with a live window (box, ideal line, number) and an ended one (box, no number). Screenshots into `.claude/sdd/wavetrend-entry-zone/`.
- [ ] Report `.claude/sdd/wavetrend-entry-zone/report.md`; commit spec and plan with the work.
