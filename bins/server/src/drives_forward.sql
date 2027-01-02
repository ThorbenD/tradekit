-- SPDX-License-Identifier: AGPL-3.0-only
-- Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

-- The fork's schema "drives_forward", version 1: the forward record of the BTC
-- intraday study (drives_forward.rs). Applied once by the recorder, in one
-- transaction with its row in fork_schema; not a refinery migration, so that
-- upstream's numbered migrations keep their order (a fork V85 would stop the
-- server at the first upstream V85, refinery's DivergentVersion).

-- Per length of bar: the close the record began at (a turn entered at it or
-- later is a forward case), and the last close whose bars are all read.
CREATE TABLE drives_forward_frame (
    frame      TEXT PRIMARY KEY,
    started_at BIGINT NOT NULL,
    done_to    BIGINT,
    updated_at BIGINT NOT NULL
);

-- A row a turn. origin: 'backfill' entered before started_at, 'live' read at
-- the close it was entered at, 'caught_up' read later (after a pause).
-- evaluated_to: the five-minute close the outcomes were played up to.
CREATE TABLE drives_forward (
    frame        TEXT NOT NULL,
    side         TEXT NOT NULL,
    third_at     BIGINT NOT NULL,
    second_at    BIGINT NOT NULL,
    push_at      BIGINT,
    turn_at      BIGINT NOT NULL,
    entry_at     BIGINT NOT NULL,
    entry        DOUBLE PRECISION NOT NULL,
    extreme      DOUBLE PRECISION NOT NULL,
    pullback     DOUBLE PRECISION NOT NULL,
    atr          DOUBLE PRECISION NOT NULL,
    score        INTEGER NOT NULL,
    tp           DOUBLE PRECISION[] NOT NULL,
    sl           DOUBLE PRECISION NOT NULL,
    passed       BOOLEAN NOT NULL,
    origin       TEXT NOT NULL CHECK (origin IN ('backfill', 'live', 'caught_up')),
    f2           BOOLEAN NOT NULL,
    f3           BOOLEAN,
    f3_oi        DOUBLE PRECISION,
    f3_imb       DOUBLE PRECISION,
    f3_status    TEXT NOT NULL CHECK (f3_status IN ('pending', 'ok', 'no_push', 'missing', 'skipped')),
    f3_note      TEXT,
    f3_tries     INTEGER NOT NULL DEFAULT 0,
    outcomes     JSONB NOT NULL DEFAULT '{}',
    done         BOOLEAN NOT NULL,
    evaluated_to BIGINT NOT NULL DEFAULT 0,
    logged_at    BIGINT NOT NULL,
    updated_at   BIGINT NOT NULL,
    PRIMARY KEY (frame, side, third_at)
);
CREATE INDEX drives_forward_open ON drives_forward (entry_at) WHERE NOT done OR f3_status = 'pending';

-- Bars Binance did not have: frame '15m' or '1h' in a read, '5m' on a trade's
-- path. from_at is the first missing bar's open, to_at the open after the last.
CREATE TABLE drives_forward_gap (
    frame   TEXT NOT NULL,
    from_at BIGINT NOT NULL,
    to_at   BIGINT NOT NULL,
    seen_at BIGINT NOT NULL,
    PRIMARY KEY (frame, from_at)
);
