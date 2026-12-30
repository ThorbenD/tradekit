// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * The release the status bar names. Its one source is scripts/release-tag.sh, the
 * script the release workflow names the release with (v + Cargo.toml's version +
 * FORK_REVISION, as v0.15.0.3), so the page shows the tag it was released under.
 * The development server adds `-dev` and the commit's short hash, as
 * v0.15.0.3-dev+e4ce912: code that runs there is not yet that release.
 */
import { execFileSync } from 'node:child_process';
import type { Plugin } from 'vite';

/** What the status bar shows for `tag`: the tag itself, or, from the development server, marked with the commit. */
export function shownVersion(tag: string, serve: boolean, hash: string): string {
  return serve ? `${tag}-dev${hash ? `+${hash}` : ''}` : tag;
}

/** `cmd args…` run in the repository's root, its output trimmed; throws, with what it said, when it fails. */
type Run = (cmd: string, args: string[]) => string;
const run: Run = (cmd, args) =>
  execFileSync(cmd, args, { cwd: new URL('..', import.meta.url), encoding: 'utf8', stdio: 'pipe' }).trim();

/** The release tag, and what the status bar shows: a build fails where the script does (no FORK_REVISION, say). */
export function releaseVersion(serve: boolean, sh: Run = run): { tag: string; shown: string } {
  const tag = sh('bash', ['scripts/release-tag.sh']);
  let hash = '';
  // A copy without git shows `-dev` alone.
  if (serve) try { hash = sh('git', ['rev-parse', '--short', 'HEAD']); } catch { /* no git */ }
  return { tag, shown: shownVersion(tag, serve, hash) };
}

/** `import.meta.env.VERSION` (the tag, for the link to its release) and `VERSION_SHOWN` (what the status bar says). */
export function releaseVersionDefines(): Plugin {
  return {
    name: 'release-version',
    config(_, { command }) {
      const { tag, shown } = releaseVersion(command === 'serve');
      return { define: { 'import.meta.env.VERSION': JSON.stringify(tag), 'import.meta.env.VERSION_SHOWN': JSON.stringify(shown) } };
    },
  };
}
