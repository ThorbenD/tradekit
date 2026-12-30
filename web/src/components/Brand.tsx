// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { brand } from '../brand';

/** The desktop top bar and the phone chart toolbar share the same brand. */
export function Brand() {
  return (
    <div class="brand">
      <img src={brand.logo} width="26" height="26" alt="" />
      <b>{brand.name}</b>
    </div>
  );
}
