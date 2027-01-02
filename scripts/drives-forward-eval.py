#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
# Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)
"""Forward check of the BTC intraday study on the server's drives_forward record.

Pre-registration: .claude/docs/specs/2027-01-02-btc-intraday-study-design.md
(section "Forward check"); plan: .claude/docs/plans/2027-01-02-btc-forward-logging.md.

The record, read only, either from the admin API, page by page (each page a file)
  GET /api/admin/drives-forward            -> page1.json, then ?after=<next> ...
or straight from the database, in one file:
  psql "$DATABASE_URL" -Atc "SELECT json_build_object(
      'frames', (SELECT coalesce(json_agg(f), '[]') FROM drives_forward_frame f),
      'gaps',   (SELECT coalesce(json_agg(g), '[]') FROM drives_forward_gap g),
      'rows',   (SELECT coalesce(json_agg(d), '[]') FROM drives_forward d))" > record.json

Funding: Binance's settled BTCUSDT rates as CSV `t,rate` (ms, rate as a fraction),
  e.g. from GET https://fapi.binance.com/fapi/v1/fundingRate?symbol=BTCUSDT&startTime=...
It must cover every trade of the cohort without a missing settlement; without it the
figures are shown as provisional and no verdict is given.

  python3 scripts/drives-forward-eval.py record.json [page2.json ...] [--funding funding.csv]
  python3 scripts/drives-forward-eval.py --self-test

Forward cases: turns entered at or after the close the record began at (the frame's
started_at), origin 'live' or 'caught_up'; backfill rows and passed turns are left out.
The cohort is the first 100 turn trades on 15m (30 on 1h, an interim look for
orientation only) in entry order: it is judged once, when it is full and every trade
of it is out, on those trades alone. Each cell counts the trades of its variant among
them; void trades (a five-minute bar Binance never had), F1 turns without entry and F3
turns with missing data are counted, not traded.

Cost model, statistics and verdict as the study (btc-backtest/scripts/sim.py and
btc-study2/scripts/study.py): base, cheap and conservative costs per fill, funding per
8h settlement held, 95 % bootstrap interval (4000 draws, seed 7), Wilson interval.
Passed: net >= +0.05 R under base costs, > 0 under conservative ones, the study's
development net R > 0 and n >= 30; strong: passed and the bootstrap's lower bound > 0.
Tradeable: strong and passed on both lengths, or positive in every calendar year."""
import bisect, json, math, random, statistics as st, sys, unittest

FIVE = 300_000
EIGHT_H = 8 * 3_600_000
SHARES = (0.5, 0.25, 0.25)
NEED = {"15m": 100, "1h": 100}
# 1h reaches its hundred only after years: a look at its first 30 meanwhile, as orientation only.
INTERIM = {"1h": 30}
MIN_N = 30
CELLS = ("M0", "V1", "V2", "V3", "F1", "F2", "F3")
# The management F1-F3 run with: the study's development choice, V1 on both lengths.
CHOSEN = {"15m": "V1", "1h": "V1"}
# Development net R per cell (base costs), from the study's single holdout run
# (btc-study2/results/holdout.json, 02.01.2027); M0 is the reference only.
DEV_NET = {
    "15m": {"V1": -0.12415295455397381, "V2": -0.13978324364215067, "V3": -0.14598434637186797, "F1": -0.09662247144050541, "F2": -0.2559583765739514, "F3": 0.03881571279343229},
    "1h": {"V1": -0.0634796325846972, "V2": -0.22733178726622758, "V3": -0.19855800496260118, "F1": -0.0023150338728977725, "F2": -1.0447849490368268, "F3": 0.6871971101383108},
}
COSTS = {
    "guenstig": dict(taker=0.05, maker=0.02, slip=0.005, stop_slip=0.01, tp_maker=True),
    "basis": dict(taker=0.05, maker=0.05, slip=0.01, stop_slip=0.02, tp_maker=False),
    "konservativ": dict(taker=0.055, maker=0.055, slip=0.03, stop_slip=0.05, tp_maker=False),
}


class Funding:
    """Settled rates; `None` for a trade without them is not allowed once loaded."""

    def __init__(self, rows):
        # Funding is settled on the 8h mark; the stamp carries a few ms of jitter. One finite rate a
        # settlement: a row twice (pages that overlap) is one, two rates for one settlement judge nothing.
        by = {}
        for t, r in rows:
            t, r = int(t), float(r)
            mark = round(t / EIGHT_H) * EIGHT_H
            if abs(t - mark) > 60_000:
                raise ValueError(f"funding at {t} is not on an 8h settlement")
            if not math.isfinite(r):
                raise ValueError(f"funding at {mark} is {r}")
            if by.setdefault(mark, r) != r:
                raise ValueError(f"funding at {mark} is both {by[mark]} and {r}")
        self.rows = sorted(by.items())
        self.t = [r[0] for r in self.rows]

    @classmethod
    def read(cls, path):
        with open(path) as fh:
            lines = [l.strip().split(",") for l in fh if l.strip()]
        return cls([l[:2] for l in lines[1:]])

    def covers(self, t0, t1):
        """Whether every 8h settlement a position held from t0 to t1 pays (t0 < mark <= t1) is there, and the ones either side."""
        if not self.t:
            return False
        have = set(self.t)
        first = t0 // EIGHT_H * EIGHT_H
        return all(m in have for m in range(first, t1 // EIGHT_H * EIGHT_H + EIGHT_H + 1, EIGHT_H))

    def pct(self, side, t0, t1):
        """Funding paid by the position between t0 (entry) and t1 (exit), % of notional. Longs pay a positive rate."""
        i, j = bisect.bisect_right(self.t, t0), bisect.bisect_right(self.t, t1)
        s = sum(self.rows[k][1] for k in range(i, j)) * 100
        return s if side == "bull" else -s


NO_FUNDING = Funding([])


def net_r(side, entry, sl, entry_t, parts, costs, funding):
    """Gross and net R of a played trade entered as a taker (sim.net_r)."""
    c = COSTS[costs]
    bear = side == "bear"
    risk = abs(entry - sl) / entry * 100
    gross = fees = fund = 0.0
    fees += c["taker"] + c["slip"]
    for share, price, t, kind in parts:
        move = ((entry - price) if bear else (price - entry)) / entry * 100
        gross += share * move
        if kind == "tp":
            fees += share * (c["maker"] if c["tp_maker"] else c["taker"] + c["slip"])
        elif kind in ("stop", "be"):
            fees += share * (c["taker"] + c["stop_slip"])
        elif kind == "time":
            fees += share * (c["taker"] + c["slip"])
        fund += share * funding.pct(side, entry_t, t + FIVE)
    return gross / risk, (gross - fees - fund) / risk


def wilson(k, n, z=1.96):
    if n == 0:
        return (float("nan"), float("nan"))
    p = k / n
    d = 1 + z * z / n
    m = (p + z * z / (2 * n)) / d
    h = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d
    return (m - h, m + h)


def boot_ci(xs, reps=4000, seed=7):
    if len(xs) < 2:
        return (float("nan"), float("nan"))
    rnd = random.Random(seed)
    ms = sorted(st.fmean(rnd.choices(xs, k=len(xs))) for _ in range(reps))
    return (ms[int(0.025 * reps)], ms[int(0.975 * reps)])


def drawdown_streak(rs):
    eq = peak = dd = 0.0
    streak = longest = 0
    for r in rs:
        eq += r
        peak = max(peak, eq)
        dd = max(dd, peak - eq)
        streak = streak + 1 if r < 0 else 0
        longest = max(longest, streak)
    return dd, longest


def load(paths):
    """Pages or one export, joined: frames by frame, gaps and rows each once."""
    frames, gaps, rows = {}, {}, {}
    for p in paths:
        with open(p) as fh:
            d = json.load(fh)
        for f in d.get("frames") or []:
            frames[f["frame"]] = f
        for g in d.get("gaps") or []:
            gaps[(g["frame"], g["from_at"])] = g
        for r in d.get("rows") or []:
            rows[(r["frame"], r["side"], r["third_at"])] = r
    return frames, list(gaps.values()), sorted(rows.values(), key=lambda r: (r["entry_at"], r["frame"], r["side"], r["third_at"]))


def year(t):
    import datetime
    return datetime.datetime.fromtimestamp(t / 1000, tz=datetime.timezone.utc).year


def plays(row, cell):
    """The played outcome of a cell for a forward row, or why there is none."""
    o = row.get("outcomes") or {}
    if cell == "F2" and not row["f2"]:
        return None, "not kept"
    if cell == "F3":
        if row["f3_status"] == "missing":
            return None, "missing"
        if row["f3_status"] == "pending":
            return None, "open"
        if not row["f3"]:
            return None, "not kept"
    key = CHOSEN[row["frame"]] if cell in ("F2", "F3") else cell
    x = o.get(key) or {}
    if not x.get("done"):
        return None, "open"
    if x.get("result") == "void":
        return None, "void"
    if x.get("result") == "none":
        return None, "no entry"
    if "parts" not in x:
        return None, "open"
    return x, None


def cell_stats(rows, cell, funding):
    trades, why = [], {}
    for r in rows:
        x, reason = plays(r, cell)
        if x is None:
            why[reason] = why.get(reason, 0) + 1
            continue
        parts = [tuple(p) for p in x["parts"]]
        hit = x["result"] in ("target", "tp1", "tp2", "tp3")
        gross, base = net_r(r["side"], x["entry"], r["sl"], x["entry_at"], parts, "basis", funding)
        cons = net_r(r["side"], x["entry"], r["sl"], x["entry_at"], parts, "konservativ", funding)[1]
        cheap = net_r(r["side"], x["entry"], r["sl"], x["entry_at"], parts, "guenstig", funding)[1]
        end = max(p[2] for p in parts)
        trades.append(dict(t=x["entry_at"], end=end, gross=gross, base=base, cons=cons, cheap=cheap, hit=hit, side=r["side"]))
    trades.sort(key=lambda x: x["t"])
    n = len(trades)
    s = dict(n=n, why=why)
    if n:
        base = [x["base"] for x in trades]
        s.update(net=st.fmean(base), gross=st.fmean(x["gross"] for x in trades), cons=st.fmean(x["cons"] for x in trades), cheap=st.fmean(x["cheap"] for x in trades))
        s["lo"], s["hi"] = boot_ci(base)
        k = sum(x["hit"] for x in trades)
        s["hit"], (s["hit_lo"], s["hit_hi"]) = k / n, wilson(k, n)
        s["dd"], s["streak"] = drawdown_streak(base)
        s["total"] = sum(base)
        years = {}
        for x in trades:
            years.setdefault(year(x["t"]), []).append(x["base"])
        s["years"] = {y: (len(v), st.fmean(v)) for y, v in sorted(years.items())}
        s["hold_h"] = st.median((x["end"] + FIVE - x["t"]) / 3_600_000 for x in trades)
    return s, trades


def verdict(frame, cell, s):
    """The pre-registered verdict, and the forward criteria alone."""
    if s["n"] < MIN_N:
        return "zu wenig Fälle", "zu wenig Fälle"
    forward = s["net"] >= 0.05 and s["cons"] > 0
    dev = DEV_NET[frame].get(cell)
    ok = forward and dev is not None and dev > 0
    fwd = ("stark" if s["lo"] > 0 else "bestanden") if forward else "nicht bestanden"
    return (("stark" if s["lo"] > 0 else "bestanden") if ok else "nicht bestanden"), fwd


def evaluate(frames, gaps, rows, funding):
    """The report as lines, and per frame and cell the verdict."""
    out, verdicts = [], {}
    out.append(f"Funding: {'geladen' if funding.rows else 'FEHLT: Zahlen vorläufig, keine Wertung'}")
    for frame in ("15m", "1h"):
        f = frames.get(frame)
        mine = [r for r in rows if r["frame"] == frame]
        out.append("")
        if f is None:
            out.append(f"== {frame}: kein Beginn gespeichert")
            continue
        started = f["started_at"]
        fwd = [r for r in mine if r["origin"] in ("live", "caught_up") and r["entry_at"] >= started and not r["passed"]]
        need = NEED[frame]
        look = INTERIM.get(frame) if len(fwd) < need else None
        interim = look is not None and len(fwd) >= look
        cohort = fwd[:look] if interim else fwd[:need]
        open_ = [r for r in cohort if not r["done"] or r["f3_status"] == "pending"]
        by_origin = {o: sum(r["origin"] == o for r in mine) for o in ("backfill", "live", "caught_up")}
        holes = [g for g in gaps if g["frame"] in (frame, "5m") and g["to_at"] > started]
        label = f" (Orientierung an {look} Fällen, keine Wertung)" if interim else ""
        out.append(f"== {frame}{label}: Beginn {started}, gelesen bis {f['done_to']}; Zeilen {len(mine)} {by_origin}, vorwärts {len(fwd)}, übersprungen (TP1 hinter Einstieg) {sum(r['passed'] for r in mine if r['entry_at'] >= started)}, Lücken {len(holes)}")
        due = len(cohort) == need
        final = due and not open_
        if not due:
            state = f"Kohorte {len(cohort)} von {need}: Zwischenstand, keine Wertung"
        elif open_:
            state = f"Kohorte voll (letzter Einstieg {cohort[-1]['entry_at']}), {len(open_)} noch offen: keine Wertung"
        else:
            state = f"Kohorte voll und aus (letzter Einstieg {cohort[-1]['entry_at']})"
        if cohort and funding.rows:
            ends = [max((p[2] for x in (r.get("outcomes") or {}).values() if isinstance(x, dict) for p in x.get("parts") or []), default=r["entry_at"]) for r in cohort]
            if not funding.covers(min(r["entry_at"] for r in cohort), max(ends) + FIVE):
                state += "; Funding deckt die Kohorte NICHT ab: keine Wertung"
                final = False
        if not funding.rows:
            final = False
        out.append(state)
        for cell in CELLS:
            s, _ = cell_stats(cohort, cell, funding)
            why = ", ".join(f"{k} {v}" for k, v in sorted(s["why"].items()))
            if s["n"] == 0:
                out.append(f"{cell}: n=0 ({why})")
                verdicts[(frame, cell)] = None
                continue
            line = (f"{cell}: n={s['n']} netto {s['net']:+.3f} R [{s['lo']:+.2f}, {s['hi']:+.2f}] brutto {s['gross']:+.3f} "
                    f"günstig {s['cheap']:+.3f} konservativ {s['cons']:+.3f} Treffer {s['hit']:.0%} [{s['hit_lo']:.0%}-{s['hit_hi']:.0%}] "
                    f"Summe {s['total']:+.1f} R DD {s['dd']:.1f} R Serie {s['streak']} Halten {s['hold_h']:.1f} h Jahre {s['years']}")
            if why:
                line += f" ({why})"
            if cell == "M0":
                line += " -> Referenz"
                verdicts[(frame, cell)] = None
            elif final:
                v, fwd_only = verdict(frame, cell, s)
                dev = DEV_NET[frame].get(cell)
                line += f" -> {v} (vorwärts allein: {fwd_only}; Studie Dev netto {dev:+.3f} R)"
                verdicts[(frame, cell)] = (v, s)
            else:
                v, fwd_only = verdict(frame, cell, s) if s["n"] else ("-", "-")
                line += f" -> keine Wertung (wäre {v}; vorwärts allein {fwd_only})"
                verdicts[(frame, cell)] = None
            out.append(line)
    out.append("")
    for (frame, cell), v in sorted(verdicts.items()):
        if v and v[0] in ("bestanden", "stark"):
            other = verdicts.get(("1h" if frame == "15m" else "15m", cell))
            both = bool(other) and other[0] in ("bestanden", "stark")
            years = v[1]["years"]
            stable = len(years) >= 2 and all(m > 0 for _, m in years.values())
            tradeable = v[0] == "stark" and (both or stable)
            out.append(f"{frame} {cell}: {v[0]}, handelbar: {'ja' if tradeable else 'nein'} (beide Längen {both}, jedes Jahr positiv {stable})")
    return out, verdicts


def main(argv):
    if argv == ["--self-test"]:
        sys.argv = sys.argv[:1]
        unittest.main(module=__name__, exit=True)
    funding = NO_FUNDING
    if "--funding" in argv:
        i = argv.index("--funding")
        funding = Funding.read(argv[i + 1])
        argv = argv[:i] + argv[i + 2:]
    if not argv:
        sys.exit(__doc__)
    frames, gaps, rows = load(argv)
    lines, _ = evaluate(frames, gaps, rows, funding)
    print("\n".join(lines))


# --- self-test: python3 scripts/drives-forward-eval.py --self-test -------------------------

def _row(i, frame="15m", result="target", origin="live", f2=False, f3_status="ok", f3=True, done=True):
    entry_at = 1_767_225_600_000 + i * 3_600_000  # 2026-01-01 on
    parts = [[1.0, 101.0 if result == "target" else 99.0, entry_at + FIVE, "tp" if result == "target" else "stop"]]
    x = dict(result=result, entry=100.0, entry_at=entry_at, parts=parts, done=True)
    return dict(frame=frame, side="bull", third_at=entry_at - 2 * FIVE, entry_at=entry_at, sl=99.0, passed=False, origin=origin, f2=f2, f3=f3, f3_status=f3_status, done=done,
                outcomes={k: x for k in ("M0", "V1", "V2", "V3", "F1")})


class SelfTest(unittest.TestCase):
    def test_costs_are_the_studys(self):
        # One R won on a taker entry and a taker target, base costs: (1 % − 0.06 % − 0.06 %) / 1 %.
        g, n = net_r("bull", 100.0, 99.0, 0, [(1.0, 101.0, 0, "tp")], "basis", NO_FUNDING)
        self.assertAlmostEqual(g, 1.0)
        self.assertAlmostEqual(n, 1.0 - 0.12)
        f = Funding([(8 * 3_600_000, 0.0001)])
        self.assertAlmostEqual(net_r("bull", 100.0, 99.0, 0, [(1.0, 101.0, 8 * 3_600_000, "tp")], "basis", f)[1], 1.0 - 0.12 - 0.01)

    def test_funding_must_cover(self):
        f = Funding([(k * EIGHT_H, 0.0001) for k in range(10)])
        self.assertTrue(f.covers(2 * EIGHT_H, 5 * EIGHT_H))
        self.assertFalse(f.covers(2 * EIGHT_H, 12 * EIGHT_H))
        holed = Funding([(k * EIGHT_H, 0.0001) for k in range(10) if k != 4])
        self.assertFalse(holed.covers(2 * EIGHT_H, 6 * EIGHT_H))

    def test_the_cohort_is_the_first_hundred_forward_turns_judged_once_with_funding(self):
        rows = [_row(i, origin="backfill") for i in range(5)] + [_row(10 + i, result="target" if i % 3 else "stop") for i in range(130)]
        frames = {"15m": dict(frame="15m", started_at=rows[5]["entry_at"], done_to=0)}
        f = Funding([(1_767_225_600_000 - EIGHT_H + k * EIGHT_H, 0.0) for k in range(200)])
        lines, v = evaluate(frames, [], rows, f)
        verdict_, s = v[("15m", "V1")]
        self.assertEqual(s["n"], 100, "the first hundred forward turns, backfill left out")
        self.assertEqual(verdict_, "nicht bestanden", "the study's development net R of V1 is below zero")
        self.assertEqual(v[("15m", "M0")], None)
        lines, v = evaluate(frames, [], rows, NO_FUNDING)
        self.assertTrue(all(x is None for x in v.values()), "no verdict without funding")

    def test_funding_is_one_rate_a_settlement_on_its_grid(self):
        base = [(k * EIGHT_H, 0.0) for k in range(-1, 4)]
        once = Funding(base)
        with_rate = Funding([(t, 0.001 if t == EIGHT_H else r) for t, r in base])
        twice = Funding([(t, 0.001 if t == EIGHT_H else r) for t, r in base] + [(EIGHT_H + 5, 0.001)])
        self.assertAlmostEqual(with_rate.pct("bull", 0, EIGHT_H), 0.1)
        self.assertAlmostEqual(twice.pct("bull", 0, EIGHT_H), 0.1, msg="a row twice is paid once")
        self.assertTrue(twice.covers(0, EIGHT_H))
        self.assertTrue(once.covers(0, 2 * EIGHT_H))
        with self.assertRaises(ValueError):
            Funding(base + [(EIGHT_H, 0.002)])
        with self.assertRaises(ValueError):
            Funding(base + [(EIGHT_H + 3_600_000, 0.001)])
        with self.assertRaises(ValueError):
            Funding(base + [(4 * EIGHT_H, float("nan"))])
        self.assertFalse(Funding([(t, r) for t, r in base if t != 2 * EIGHT_H]).covers(0, 3 * EIGHT_H), "the grid, not the spacing of what is there")

    def test_an_hour_is_judged_at_a_hundred_and_looked_at_as_orientation_from_thirty(self):
        rows = [_row(i, frame="1h") for i in range(110)]
        frames = {"1h": dict(frame="1h", started_at=0, done_to=0)}
        f = Funding([(1_767_225_600_000 - EIGHT_H + k * EIGHT_H, 0.0) for k in range(200)])
        lines, v = evaluate(frames, [], rows, f)
        self.assertEqual(v[("1h", "V1")][1]["n"], 100, "judged on its first hundred")
        lines, v = evaluate(frames, [], rows[:40], f)
        self.assertTrue(any("Orientierung an 30" in l for l in lines), lines)
        self.assertIsNone(v[("1h", "V1")])

    def test_open_void_and_missing_are_counted_not_traded(self):
        rows = [_row(i) for i in range(30)] + [_row(40, result="void"), _row(41, f3_status="missing", f3=None), _row(42, done=False)]
        s, _ = cell_stats(rows, "V1", NO_FUNDING)
        self.assertEqual(s["why"].get("void"), 1)
        s, _ = cell_stats(rows, "F3", NO_FUNDING)
        self.assertEqual(s["why"].get("missing"), 1)
        lines, v = evaluate({"15m": dict(frame="15m", started_at=0, done_to=0)}, [], rows, NO_FUNDING)
        self.assertTrue(any("Kohorte 33 von 100" in l for l in lines), lines)


if __name__ == "__main__":
    main(sys.argv[1:])
