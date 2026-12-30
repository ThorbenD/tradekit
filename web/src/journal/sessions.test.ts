// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/// <reference lib="deno.ns" />
import { assertEquals } from 'jsr:@std/assert';
import { hoursOf, sessionOf, SESSIONS } from './sessions.ts';

const at = (iso: string) => Date.parse(`${iso}Z`);

Deno.test('a day goes from Asia to London to New York to the late hours, as the chart has it', () => {
  // Winter: London opens at 08:00 UTC, New York at 14:30 and closes at 21:00.
  const winter = ['00:00', '07:59', '08:00', '14:29', '14:30', '20:59', '21:00', '23:59'].map((t) => sessionOf(at(`2026-12-30T${t}`)));
  assertEquals(winter, ['Asia', 'Asia', 'London', 'London', 'New York', 'New York', 'Late', 'Late']);
  // Summer: an hour earlier, all three.
  const summer = ['06:59', '07:00', '13:29', '13:30', '19:59', '20:00'].map((t) => sessionOf(at(`2026-07-15T${t}`)));
  assertEquals(summer, ['Asia', 'London', 'London', 'New York', 'New York', 'Late']);
  // Between New York's change (8 March) and London's (29 March): London at 08:00, New York at 13:30.
  assertEquals(['07:30', '13:30'].map((t) => sessionOf(at(`2026-03-16T${t}`))), ['Asia', 'New York']);
});

Deno.test('the hours are the two cities’ own, every day of twelve years', () => {
  const clock = (zone: string) => new Intl.DateTimeFormat('en-GB', { timeZone: zone, hour: '2-digit', minute: '2-digit' });
  const [london, york] = [clock('Europe/London'), clock('America/New_York')];
  for (let day = at('2018-01-01T00:00'); day < at('2030-01-01T00:00'); day += 86_400_000) {
    const [l, n, late] = [hoursOf('London', day), hoursOf('New York', day), hoursOf('Late', day)];
    const said = [london.format(l.from), york.format(n.from), york.format(n.to)];
    if (said.join() !== '08:00,09:30,16:00') throw new Error(`${new Date(day).toISOString()} ${said}`);
    assertEquals([hoursOf('Asia', day).to, l.to, n.to, late.to], [l.from, n.from, late.from, day + 86_400_000]);
    for (const s of SESSIONS) assertEquals([sessionOf(hoursOf(s, day).from), sessionOf(hoursOf(s, day).to - 1)], [s, s]);
  }
});
