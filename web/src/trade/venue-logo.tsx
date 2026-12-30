// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { brand } from '../brand';
import { Show } from 'solid-js';
import { EXCHANGES, ExchangeLogo, type ExchangeId } from '../lib/exchanges';

/** A trading account's mark: its exchange's own; Training’s, the TK monogram (it is no exchange's account). */
export function VenueLogo(props: { venue: string; size?: number }) {
  return (
    <Show when={props.venue !== 'paper'} fallback={<img class="venue-owl" src={brand.logo} width={props.size ?? 16} height={props.size ?? 16} alt="" />}>
      <ExchangeLogo exchange={EXCHANGES[props.venue as ExchangeId]} size={props.size} />
    </Show>
  );
}
