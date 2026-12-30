// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

import { For, untrack } from 'solid-js';
import { tl } from '../lib/i18n';
import { FOOTPRINT_EXTRAS, FOOTPRINT_LIMITS, type ChartPanelState, type FootprintMore } from '../workspace/model';
import './footprint-menu.css';

type Key = keyof typeof FOOTPRINT_LIMITS;

/** A footprint's own settings: where its candle stands, what counts as an imbalance, and the levels carried on until price is back. */
export default function FootprintMenu(props: { ref: (el: HTMLDivElement) => void; left: number; panel: ChartPanelState; onChange(more: FootprintMore): void; onValueArea(on: boolean): void }) {
  const more = () => props.panel.footprintMore ?? {};
  const set = (patch: FootprintMore) => props.onChange({ ...more(), ...patch });
  const mode = () => props.panel.footprintMode;
  /** The modes with two columns, which the candle may stand beside or between. */
  const either = () => ['bidask', 'split', 'deltavolume'].includes(mode());
  const middle = () => mode() === 'sides' || (more().centre === true && either());
  /** A number as it is typed; emptied, or out of range, the default. */
  const Figure = (p: { of: Key; label: string; tip: string; none: string }) => (
    <label class="fpm-row" classList={{ off: more().imbalancesOff }} data-tip={p.tip}>
      <span>{tl(p.label)}</span>
      <input
        class="box num"
        inputmode="decimal"
        disabled={more().imbalancesOff}
        // Not followed while it is typed in: "2." would lose its point.
        value={untrack(() => more()[p.of] ?? '')}
        placeholder={p.none}
        onInput={(e) => {
          const typed = Number(e.currentTarget.value.replace(',', '.') || NaN);
          const [least, most] = FOOTPRINT_LIMITS[p.of];
          set({ [p.of]: typed >= least && typed <= most && typed > 0 ? (p.of === 'stack' ? Math.round(typed) : typed) : undefined });
        }}
        onBlur={(e) => (e.currentTarget.value = `${more()[p.of] ?? ''}`)}
        onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
      />
    </label>
  );
  const Switch = (p: { label: string; tip: string; on: boolean; disabled?: boolean; flip(): void }) => (
    <button role="menuitemcheckbox" aria-checked={p.on} disabled={p.disabled} data-tip={p.tip} onClick={() => p.flip()}>
      <span>{tl(p.label)}</span>
      <span class={p.on ? 'bull' : 'dim'}>{tl(p.on ? 'on' : 'off')}</span>
    </button>
  );
  return (
    <div class="menu fpm" role="menu" ref={props.ref} style={{ left: `${props.left}px`, top: '25px' }} onPointerDown={(e) => e.stopPropagation()}>
      <div class="menu-head">{tl('Candle')}</div>
      <div class="group tpo-periods" data-tip="In the middle, on Bid × Ask, Split and Delta × Volume; Two-sided always has it there">
        <For each={[false, true]}>
          {(at) => (
            <button role="menuitemradio" aria-checked={middle() === at} classList={{ cur: middle() === at }} disabled={!either()} onClick={() => set({ centre: at || undefined })}>
              <span>{tl(at ? 'Middle' : 'Left')}</span>
            </button>
          )}
        </For>
      </div>
      <hr />
      <div class="menu-head">{tl('Boxes')}</div>
      <Switch label={FOOTPRINT_EXTRAS[0]!.label} tip={FOOTPRINT_EXTRAS[0]!.tip} on={props.panel.footprintValueArea} flip={() => props.onValueArea(!props.panel.footprintValueArea)} />
      <Switch label="POC" tip="Outline each bar’s busiest row" on={!more().pocOff} flip={() => set({ pocOff: !more().pocOff || undefined })} />
      <hr />
      <div class="menu-head">{tl('Imbalances')}</div>
      <Switch label="Ring them" tip="A side that traded several times what the other side did one row away" on={!more().imbalancesOff} flip={() => set({ imbalancesOff: !more().imbalancesOff || undefined })} />
      <Figure of="ratio" label="Ratio" tip="How many times the other side’s volume, one row away, a side must reach" none="2.5" />
      <Figure of={props.panel.footprintUnit === 'usd' ? 'minUsd' : 'minCoins'} label={props.panel.footprintUnit === 'usd' ? 'Minimum, USD' : 'Minimum, coins'} tip="The least that side must have traded. Empty leaves out rows under 4% of the bar’s loudest" none={tl('auto')} />
      <Figure of="stack" label="Rows in a stack" tip="Imbalances one over another, on the same side, that are marked as a stack" none="3" />
      <hr />
      <div class="menu-head">{tl('Naked levels')}</div>
      <Switch label="Naked POC" tip="Each bar’s busiest row runs right until price trades back in it" on={more().nakedPoc === true} flip={() => set({ nakedPoc: !more().nakedPoc || undefined })} />
      <Switch label="Naked stacks" tip="Each stack of imbalances runs right until price trades back in it" disabled={more().imbalancesOff} on={more().nakedStacks === true} flip={() => set({ nakedStacks: !more().nakedStacks || undefined })} />
    </div>
  );
}
