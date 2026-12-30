// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * A trade's steps in the form, a line each in the order they are told, its entries
 * and then its exits: a price, a time and a size; at the end what those coins are,
 * or what that step made.
 */
import { Index, Show } from 'solid-js';
import { tl, tlf } from '../lib/i18n';
import { Icon } from '../lib/icons';
import { MAX_LEGS } from './legs';
import { typedTime } from './model';
import { moment, Pick, ShareSlider } from './parts';
import { say } from './say';
import { pctOf, Splits, type StepHint, without, withOneMore } from './StepBox';
import { sharesOf, slid, step, type Step, type Unit } from './steps';

/** A time in a box of the form: written short, and set with the browser's own picker over it on a phone, where there is no room for both. */
export const When = (props: { value: string; label: string; disabled?: boolean; onInput: (v: string) => void }) => (
  <span class="tf-when" classList={{ off: props.disabled }}>
    <span class="num" aria-hidden="true">{Number.isNaN(typedTime(props.value)) ? '' : moment(typedTime(props.value))}</span>
    <input class="jr-in num" type="datetime-local" aria-label={props.label} value={props.value} disabled={props.disabled} onInput={(e) => props.onInput(e.currentTarget.value)} />
  </span>
);

export function StepLines(props: {
  ins: Step[];
  /** Left out where price says how it goes. */
  outs: Step[] | null;
  onIns: (steps: Step[]) => void;
  onOuts: (steps: Step[]) => void;
  unit: Unit;
  onUnit: (u: Unit) => void;
  coin: string;
  /** When the first went in, and all of it was out: what a step with no time of its own goes by. */
  opened: string;
  closed: string;
  onOpened: (v: string) => void;
  onClosed: (v: string) => void;
  /** The times cannot be set: price says when. */
  timed: boolean;
  /** Entries after the first have no time yet: price is to reach them. */
  planned: boolean;
  focus: boolean;
  inHint: (i: number) => StepHint | undefined;
  outHint: (i: number) => StepHint | undefined;
}) {
  let box: HTMLElement | undefined;
  const change = (steps: Step[], i: number, to: Partial<Step>) => steps.map((s, j) => (j === i ? { ...s, ...to } : s));
  const last = (way: 'in' | 'out') => queueMicrotask(() => [...(box?.querySelectorAll<HTMLInputElement>(`.tf-step.${way} .price`) ?? [])].at(-1)?.focus());
  const more = (label: string, tip: string, onClick: () => void) => (
    <button type="button" class="tf-another" data-tip={tip} onClick={onClick}>
      <Icon name="plus" size={11} />
      <span>{tl(label)}</span>
    </button>
  );
  const name = (way: 'in' | 'out', i: number, many: boolean) => `${say(way === 'in' ? 'Entry' : 'Exit')}${many ? ` ${i + 1}` : ''}`;
  const price = (label: string, value: () => string, onInput: (v: string) => void, blank: string, focus = false) => (
    <input
      class="jr-in num price"
      inputmode="decimal"
      autocomplete="off"
      aria-label={tlf('{0}: price', label)}
      placeholder={blank}
      value={value()}
      onInput={(e) => onInput(e.currentTarget.value)}
      onFocus={(e) => e.currentTarget.select()}
      ref={(el) => focus && queueMicrotask(() => el.focus())}
    />
  );
  const tail = (hint: StepHint | undefined, many: boolean, label: string, onRemove: () => void) => (
    <span class="tail">
      <span class={`num ${hint?.tone || 'muted'}`}>{hint?.text ?? ''}</span>
      <Show when={many}>
        <button type="button" class="iconbtn" aria-label={tlf('Take out {0}', label)} onClick={onRemove}>
          <Icon name="close" size={11} />
        </button>
      </Show>
    </span>
  );
  const manyIn = () => props.ins.length > 1;
  const manyOut = () => (props.outs?.length ?? 0) > 1;
  /** Nothing out yet, while it is one step with no price. */
  const still = () => props.outs !== null && !manyOut() && props.outs[0]!.price.trim() === '';
  return (
    <section class="tf-steps" ref={box}>
      <div class="tf-step names" aria-hidden="true">
        <span />
        <span>{tl('Price')}</span>
        <span>{say('When')}</span>
        <span>{tl('Size')}</span>
        <Pick items={[['margin', '$'], ['coins', props.coin]] as const} value={props.unit} label="Size in" onChange={props.onUnit} class="units" />
      </div>
      {/* By place, not by item: each line keeps its fields, and the focus, as it is typed in. */}
      <Index each={props.ins}>
        {(s, i) => {
          const label = () => name('in', i, manyIn());
          return (
            <div class="tf-step in">
              <span class="way">
                <span>{say('Entry')}</span>
              </span>
              {price(label(), () => s().price, (v) => props.onIns(change(props.ins, i, { price: v })), '', props.focus && i === 0)}
              <When
                label={tlf('{0}: when', label())}
                value={i === 0 ? props.opened : props.planned ? '' : s().at || props.opened}
                disabled={!props.timed || (i > 0 && props.planned)}
                onInput={(v) => (i === 0 ? props.onOpened(v) : props.onIns(change(props.ins, i, { at: v })))}
              />
              <input
                class="jr-in num"
                inputmode="decimal"
                autocomplete="off"
                aria-label={props.unit === 'margin' ? tlf('{0}: margin in dollars', label()) : tlf('{0}: size in coins', label())}
                value={s().size}
                onInput={(e) => props.onIns(change(props.ins, i, { size: e.currentTarget.value }))}
                onFocus={(e) => e.currentTarget.select()}
              />
              {tail(props.inHint(i), manyIn() && i > 0, label(), () => props.onIns(props.ins.filter((_, j) => j !== i)))}
            </div>
          );
        }}
      </Index>
      <Show when={props.outs}>
        {(outs) => (
          <Index each={outs()}>
            {(s, i) => {
              const label = () => name('out', i, manyOut());
              return (
                <div class="tf-step out" classList={{ still: still() }}>
                  <span class="way">
                    <span>{say('Exit')}</span>
                  </span>
                  {price(label(), () => s().price, (v) => props.onOuts(change(outs(), i, { price: v })), manyOut() ? '' : tl('Still open'))}
                  <When
                    label={tlf('{0}: when', label())}
                    value={still() ? '' : s().at || props.closed}
                    disabled={still() || !props.timed}
                    onInput={(v) => (manyOut() ? props.onOuts(change(outs(), i, { at: v })) : (props.onClosed(v), props.onOuts(change(outs(), i, { at: '' }))))}
                  />
                  <span class="sb-size pct">
                    <input
                      class="jr-in num"
                      inputmode="decimal"
                      autocomplete="off"
                      aria-label={tlf('{0}: share in per cent', label())}
                      placeholder={pctOf(outs(), i)}
                      value={s().size}
                      onInput={(e) => props.onOuts(change(outs(), i, { size: e.currentTarget.value }))}
                      onFocus={(e) => e.currentTarget.select()}
                    />
                  </span>
                  {tail(props.outHint(i), manyOut(), label(), () => props.onOuts(without(outs(), i)))}
                  <Show when={manyOut()}>
                    <ShareSlider pct={sharesOf(outs())[i] ?? 0} label={tlf('{0}: share in per cent', label())} onPct={(v) => props.onOuts(slid(outs(), i, v))} />
                  </Show>
                </div>
              );
            }}
          </Index>
        )}
      </Show>
      <div class="tf-step foot">
        <Show when={props.ins.length < MAX_LEGS}>
          {more('Another entry', 'In again at another price: the average is worked out for you', () => (props.onIns([...props.ins, step('', props.ins[props.ins.length - 1]!.size)]), last('in')))}
        </Show>
        <Show when={props.outs !== null && props.outs.length < MAX_LEGS}>
          {more('Out in parts', 'Another price, for its share of the position', () => (props.onOuts(withOneMore(props.outs!)), last('out')))}
        </Show>
        <Show when={manyOut()}>
          <Splits steps={props.outs!} onSteps={props.onOuts} />
        </Show>
      </div>
    </section>
  );
}
