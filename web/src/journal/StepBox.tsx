// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * One side of a trade in a form: where it went in, where it came out, its stop
 * or its target. One price is one field; a tap adds another, and then each is a
 * row with its size or its share, split evenly until one is typed.
 */
import { For, Index, type JSX, Show } from 'solid-js';
import { tl, tlf } from '../lib/i18n';
import { say } from './say';
import { Icon } from '../lib/icons';
import { MAX_LEGS } from './legs';
import { ShareSlider } from './parts';
import { sharesOf, sizeIn, slid, split, SPLITS, step, type Step } from './steps';

export interface StepHint {
  text: string;
  tone?: string;
}

export function StepBox(props: {
  title: string;
  /** What each row counts: a size of its own, or a share of the position. */
  by: 'size' | 'share';
  /** The last always takes what is left: a stop or a target closes all there is. */
  rest?: boolean;
  /** The button for one more, and what it does. */
  more: string;
  tip: string;
  steps: Step[];
  onSteps: (steps: Step[]) => void;
  /** What a blank first price means. */
  blank?: string;
  tone?: 'bull' | 'bear';
  hint: (i: number) => StepHint | undefined;
  /** A time for each, on a line under it. */
  times?: boolean;
  focus?: boolean;
  /** Beside the title. */
  head?: JSX.Element;
  /** The fields beside its price while it is one. */
  children?: JSX.Element;
  /** Under the rows, once they are more. */
  foot?: JSX.Element;
}) {
  let box: HTMLElement | undefined;
  const many = () => props.steps.length > 1;
  const set = (i: number, change: Partial<Step>) => props.onSteps(props.steps.map((s, j) => (j === i ? { ...s, ...change } : s)));
  const add = () => {
    const last = props.steps[props.steps.length - 1]!;
    // Shares that already come to all of it start over even, or the new one would be left nothing.
    const full = props.by === 'share' && props.steps.reduce((sum, s) => sum + (s.size.trim() === '' ? 0 : sizeIn(s)), 0) >= 99.99;
    const kept = full ? props.steps.map((s) => ({ ...s, size: '' })) : props.steps;
    props.onSteps([...kept, props.by === 'size' ? step('', last.size) : step()]);
    queueMicrotask(() => box?.querySelector<HTMLInputElement>('.sb-row:last-of-type .sb-price')?.focus());
  };
  const remove = (i: number) => {
    const left = props.steps.filter((_, j) => j !== i);
    props.onSteps(props.by === 'share' && left.length === 1 ? [{ ...left[0]!, size: '' }] : left);
  };
  const shares = () => sharesOf(props.steps);
  const pct = (i: number) => String(Number((shares()[i] ?? 0).toFixed(1)));
  const isSplit = (parts: readonly number[]) => parts.every((p, i) => Math.abs((shares()[i] ?? 0) - p) < 0.7);
  const price = (i: number, row: () => Step) => (
    <input
      class="jr-in num sb-price"
      inputmode="decimal"
      autocomplete="off"
      aria-label={many() ? tlf('{0} {1}: price', say(props.title), i + 1) : tlf('{0}: price', say(props.title))}
      placeholder={many() ? tl('Price') : props.blank ? say(props.blank) : ''}
      value={row().price}
      onInput={(e) => set(i, { price: e.currentTarget.value })}
      onFocus={(e) => e.currentTarget.select()}
      ref={(el) => props.focus && i === 0 && queueMicrotask(() => el.focus())}
    />
  );
  const hint = (i: number) => <Show when={props.hint(i)}>{(h) => <span class={`sb-hint num ${h().tone || 'dim'}`}>{h().text}</span>}</Show>;
  return (
    <section class="sb" classList={{ many: many(), shares: props.by === 'share', [props.tone ?? '']: !!props.tone }} ref={box}>
      <header class="sb-head">
        <h3>{say(props.title)}</h3>
        {props.head}
        <span class="grow" />
        <Show when={props.by === 'share' && SPLITS[props.steps.length]}>
          {(list) => (
            <span class="sb-splits num" role="group" aria-label={tl('Split it')}>
              <For each={list()}>
                {(parts) => (
                  <button type="button" classList={{ on: isSplit(parts) }} aria-pressed={isSplit(parts)} data-tip={tlf('Split it {0}', parts.map((p) => `${p}%`).join(', '))} onClick={() => props.onSteps(split(props.steps, parts))}>
                    <span>{parts.join('/')}</span>
                  </button>
                )}
              </For>
            </span>
          )}
        </Show>
        <Show when={props.steps.length < MAX_LEGS}>
          <button type="button" class="sb-more" data-tip={props.tip} onClick={add}>
            <Icon name="plus" size={10} />
            <span>{tl(props.more)}</span>
          </button>
        </Show>
      </header>
      <Show
        when={many()}
        fallback={
          <div class="sb-one">
            <label class="jd-field">
              <span class="jd-label">{tl('Price')}</span>
              {price(0, () => props.steps[0]!)}
              {hint(0)}
            </label>
            {props.children}
          </div>
        }
      >
        {/* By place, not by item: each row keeps its fields, and the focus, as it is typed in. */}
        <Index each={props.steps}>
          {(row, i) => {
            const last = () => props.rest === true && i === props.steps.length - 1;
            return (
              <div class="sb-row">
                <span class="sb-n num">{i + 1}</span>
                {price(i, row)}
                <Show
                  when={!last()}
                  fallback={
                    <span class="sb-rest num" data-tip="What the others leave: this one closes all there is">
                      <span>
                        {tl('rest')} {pct(i)}%
                      </span>
                    </span>
                  }
                >
                  <Show when={props.by === 'share'}>
                    <ShareSlider pct={shares()[i] ?? 0} label={tlf('{0} {1}: share in per cent', say(props.title), i + 1)} onPct={(v) => props.onSteps(slid(props.steps, i, v))} />
                  </Show>
                  <span class="sb-size" classList={{ pct: props.by === 'share' }}>
                    <input
                      class="jr-in num"
                      inputmode="decimal"
                      autocomplete="off"
                      aria-label={tlf(props.by === 'share' ? '{0} {1}: share in per cent' : '{0} {1}: size', say(props.title), i + 1)}
                      placeholder={props.by === 'share' ? pct(i) : ''}
                      value={row().size}
                      onInput={(e) => set(i, { size: e.currentTarget.value })}
                      onFocus={(e) => e.currentTarget.select()}
                    />
                  </span>
                </Show>
                {hint(i)}
                <button type="button" class="iconbtn sb-x" aria-label={tlf('Take out {0} {1}', say(props.title), i + 1)} onClick={() => remove(i)}>
                  <Icon name="close" size={11} />
                </button>
                <Show when={props.times && (props.by === 'share' || i > 0)}>
                  <input class="jr-in sb-at" type="datetime-local" aria-label={tlf('{0} {1}: when', say(props.title), i + 1)} value={row().at} onInput={(e) => set(i, { at: e.currentTarget.value })} />
                </Show>
              </div>
            );
          }}
        </Index>
        <Show when={props.foot}>
          <div class="sb-foot">{props.foot}</div>
        </Show>
      </Show>
    </section>
  );
}
