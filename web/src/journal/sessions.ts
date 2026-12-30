// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * Which session a moment falls in: Asia, London, New York, or the late hours after
 * it until Asia's next. The hours are the chart's own session profiles' (`london`
 * and `new_york` in crates/core/src/time.rs), summer time with them, so a trade is
 * never in one session here and in another there. It is worked out from when the
 * trade was in and out: nothing is typed, and nothing more is stored.
 */
const [DAY, MINUTE] = [86_400_000, 60_000];

export type Session = 'Asia' | 'London' | 'New York' | 'Late';
export const SESSIONS: readonly Session[] = ['Asia', 'London', 'New York', 'Late'];

/** Midnight UTC of the `n`th Sunday of a month, 0 for its last. */
function sunday(year: number, month: number, n: number): number {
  if (n === 0) {
    const last = new Date(Date.UTC(year, month + 1, 0));
    return last.getTime() - last.getUTCDay() * DAY;
  }
  const first = new Date(Date.UTC(year, month, 1));
  return first.getTime() + (((7 - first.getUTCDay()) % 7) + 7 * (n - 1)) * DAY;
}

/** Where each session after Asia begins on the UTC day a moment is of, in minutes past its midnight. */
function starts(ms: number): { day: number; at: [number, number, number] } {
  const day = Math.floor(ms / DAY) * DAY;
  const year = new Date(day).getUTCFullYear();
  const london = day >= sunday(year, 2, 0) && day < sunday(year, 9, 0) ? 60 : 0;
  const behind = day >= sunday(year, 2, 2) && day < sunday(year, 10, 1) ? 240 : 300;
  return { day, at: [480 - london, 570 + behind, 960 + behind] };
}

export function sessionOf(ms: number): Session {
  const { day, at } = starts(ms);
  const minute = (ms - day) / MINUTE;
  return SESSIONS[at.filter((from) => minute >= from).length]!;
}

/** From when to when a session is on the day of `ms`. */
export function hoursOf(s: Session, ms: number): { from: number; to: number } {
  const { day, at } = starts(ms);
  const edges = [0, ...at, 1440];
  const i = SESSIONS.indexOf(s);
  return { from: day + edges[i]! * MINUTE, to: day + edges[i + 1]! * MINUTE };
}
