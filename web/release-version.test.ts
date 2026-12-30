// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { assertEquals, assertThrows } from 'jsr:@std/assert';
import { releaseVersion, shownVersion } from './release-version.ts';

Deno.test('a build shows the release tag as it is', () => {
  assertEquals(shownVersion('v0.15.0.3', false, 'e4ce912'), 'v0.15.0.3');
});

Deno.test('the development server marks the tag with the commit, or with -dev alone without git', () => {
  assertEquals(shownVersion('v0.15.0.3', true, 'e4ce912'), 'v0.15.0.3-dev+e4ce912');
  assertEquals(shownVersion('v0.15.0.3', true, ''), 'v0.15.0.3-dev');
});

/** A stand-in for the shell: the tag script answers `tag`, git answers `hash` or fails. */
const shell = (tag: string, hash: string | null) => (cmd: string, args: string[]) => {
  if (cmd === 'bash' && args.join(' ') === 'scripts/release-tag.sh') return tag;
  if (cmd === 'git' && hash !== null) return hash;
  throw new Error(`${cmd} failed`);
};

Deno.test('the tag is the release script\'s, git is asked only on the development server', () => {
  assertEquals(releaseVersion(false, shell('v0.15.0.3', null)), { tag: 'v0.15.0.3', shown: 'v0.15.0.3' });
  assertEquals(releaseVersion(true, shell('v0.15.0.3', 'e4ce912')), { tag: 'v0.15.0.3', shown: 'v0.15.0.3-dev+e4ce912' });
  assertEquals(releaseVersion(true, shell('v0.15.0.3', null)), { tag: 'v0.15.0.3', shown: 'v0.15.0.3-dev' });
});

Deno.test('a broken release script stops the build instead of showing no version', () => {
  assertThrows(() => releaseVersion(false, () => { throw new Error('release-tag: FORK_REVISION is missing'); }), Error, 'FORK_REVISION');
});
