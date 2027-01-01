// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

/**
 * The saved orders under the ticket's size slider: a box each, its size on one line and its stop on the next,
 * and a + for another until there are ten. One picked fills the ticket and sends nothing; picked again, it is
 * let go. Under them, only while there is something to say, the one picked in words, or the form that adds or
 * changes one. The ticket's own grid (`.om-sizing`) lays the parts out.
 */
import { createMemo, createSignal, For, Show } from 'solid-js';
import { tl, tlf } from '../lib/i18n';
import { doc, update } from '../workspace/store';
import { usd } from './format';
import { inFull } from './price-text';
import { boxFits, boxName, boxOk, boxWorth, MAX_BOXES, readBoxes, type BoxOn, type OrderBox } from './order-boxes';

export const same = (a: OrderBox | null, b: OrderBox | null) => !!a && !!b && a.by === b.by && a.amount === b.amount && a.sl === b.sl && a.coin === b.coin;

/** The boxes alone, to fill the Scale tab's own size and stop, which are in USD or a risk: only those; nothing where
 *  none is saved (the other tabs save them). */
export function BoxPicks(props: { picked: (b: OrderBox) => boolean; pick: (b: OrderBox) => void }) {
  const boxes = createMemo(() => readBoxes(doc.orderBoxes).filter((b) => b.by === 'value' || b.by === 'risk'));
  return (
    <Show when={boxes().length}>
      <div class="om-boxes pick num" role="group" aria-label={tl('Saved orders')}>
        <For each={boxes()}>
          {(b) => (
            <button data-pick="" classList={{ on: props.picked(b) }} aria-pressed={props.picked(b)} data-tip="Fills the ladder's size and its stop, so far past the last order; nothing is sent" onClick={() => props.pick(b)}>
              <b>{boxName(b)}</b>
              <span>SL {b.sl}%</span>
            </button>
          )}
        </For>
      </div>
    </Show>
  );
}

export function OrderBoxes(props: { picked: OrderBox | null; pick: (b: OrderBox | null) => void; on: BoxOn; top: number; stopOff: boolean }) {
  const boxes = createMemo(() => readBoxes(doc.orderBoxes));
  /** The box being changed, by its place; the list's length for a new one; null with the form shut. */
  const [editing, setEditing] = createSignal<number | null>(null);
  const [by, setBy] = createSignal<OrderBox['by']>('value');
  const [amount, setAmount] = createSignal('');
  const [sl, setSl] = createSignal('');
  const [no, setNo] = createSignal('');
  /** The coin of one sized in it: its own while it is changed, else the ticket's. */
  const [coin, setCoin] = createSignal('');
  const draft = (): OrderBox => ({ by: by(), amount: Number(amount()), sl: Number(sl()), ...(by() === 'coin' ? { coin: coin() } : {}) });
  const sizeBy = (to: OrderBox['by'], n: string) => by() !== to && (setBy(to), setAmount(n), setNo(''));

  const edit = (i: number) => {
    const b: OrderBox = boxes()[i] ?? { by: 'value', amount: 500, sl: 1 };
    setCoin(b.coin ?? props.on.coin), setBy(b.by), setAmount(inFull(b.amount)), setSl(String(b.sl)), setNo(''), setEditing(i);
  };
  const keep = (list: OrderBox[]) => update((d) => void (d.orderBoxes = list));
  const save = () => {
    const b = draft();
    const i = editing()!;
    if (!boxOk(b)) return setNo(tl(b.sl > 0 && b.sl < 100 ? (b.by === 'risk' ? 'Enter a risk between 0 and 100%' : b.by === 'value' ? 'Enter an order value over 0' : 'Enter a size over 0') : 'Enter a stop between 0 and 100%'));
    if (boxes().some((x, n) => n !== i && same(x, b))) return setNo(tl('You have that one already'));
    keep(i < boxes().length ? boxes().map((x, n) => (n === i ? b : x)) : [...boxes(), b]);
    setEditing(null);
    if (boxFits(b, props.on.coin)) props.pick(b);
  };
  const drop = () => {
    const i = editing()!;
    if (same(boxes()[i]!, props.picked)) props.pick(null);
    keep(boxes().filter((_, n) => n !== i));
    setEditing(null);
  };
  /** What one comes to on this account. */
  const say = (b: OrderBox) => {
    if (!boxFits(b, props.on.coin)) return tlf('For {0} only', b.coin!);
    const worth = boxWorth(b, props.on);
    if (!(worth > 0)) return b.by === 'coin' ? '—' : tl(b.by === 'margin' ? 'Waiting for account leverage' : 'Its size comes with the account');
    return `${tlf('{0} order, loses {1} at the stop', usd(worth), usd((worth * b.sl) / 100))}${props.top > 0 && worth > props.top ? ` · ${tl('more than this account can open now')}` : ''}`;
  };
  const over = (b: OrderBox) => props.top > 0 && boxWorth(b, props.on) > props.top;
  const keys = (e: KeyboardEvent) => {
    if (e.key === 'Enter') e.preventDefault(), save();
    if (e.key === 'Escape') e.stopPropagation(), setEditing(null);
  };

  return (
    <>
      <div class="om-boxes num" role="group" aria-label={tl('Saved orders')}>
        <For each={boxes()}>
          {(b, i) => (
            <button
              classList={{ on: same(b, props.picked), edit: editing() === i(), off: !boxFits(b, props.on.coin) }}
              aria-disabled={!boxFits(b, props.on.coin)}
              aria-pressed={same(b, props.picked)}
              data-tip={boxFits(b, props.on.coin) ? 'Fills the size, and a stop this far from the entry; nothing is sent. Right-click to change it' : tlf('For {0} only', b.coin!)}
              onClick={() => boxFits(b, props.on.coin) && (setEditing(null), props.pick(same(b, props.picked) ? null : b))}
              onContextMenu={(e) => (e.preventDefault(), edit(i()))}
            >
              <b>{boxName(b, tl('Margin'))}</b>
              <span>SL {b.sl}%</span>
            </button>
          )}
        </For>
        <Show when={boxes().length < MAX_BOXES}>
          <button class="add" classList={{ edit: editing() === boxes().length }} aria-label={tl('Save an order')} data-tip="A box with a size and a stop, one tap from the ticket" onClick={() => (editing() === boxes().length ? setEditing(null) : edit(boxes().length))}>
            <Show when={!boxes().length} fallback={<b>+</b>}>
              <b>+ {tl('Save an order')}</b>
            </Show>
          </button>
        </Show>
      </div>
      <Show when={editing() !== null} fallback={
        <Show when={props.picked}>
          {(b) => (
            <div class="om-box-more om-box-said" classList={{ warn: over(b()) }}>
              <span>{props.stopOff ? tl('Its size only: the ticket has a stop of its own, or only reduces') : say(b())}</span>
              <Show when={boxes().some((x) => same(x, b()))}>
                <button class="tb" onClick={() => edit(boxes().findIndex((x) => same(x, b())))}>
                  <span>{tl('Edit')}</span>
                </button>
              </Show>
            </div>
          )}
        </Show>
      }>
        <div class="om-box-more om-box-form" onKeyDown={keys}>
          <div class="om-box-seg">
            <button classList={{ on: by() !== 'risk' }} aria-pressed={by() !== 'risk'} onClick={() => by() === 'risk' && sizeBy('value', '500')}>
              <span>{tl('Order value')}</span>
            </button>
            <button classList={{ on: by() === 'risk' }} aria-pressed={by() === 'risk'} data-tip="Sized so the stop loses this share of the account, before fees" onClick={() => sizeBy('risk', '1')}>
              <span>{tl('Risk')}</span>
            </button>
          </div>
          <label class="om-field">
            <span>{tl(by() === 'risk' ? 'Risk %' : by() === 'margin' ? 'Margin' : by() === 'coin' ? 'Qty' : 'Value')}</span>
            <input class="om-input num" inputmode="decimal" value={amount()} onInput={(e) => (setAmount(e.currentTarget.value), setNo(''))} />
            <Show when={by() !== 'risk'}>
              <select aria-label={tl('Size')} value={by()} onChange={(e) => sizeBy(e.currentTarget.value as OrderBox['by'], { value: '500', margin: '50' }[e.currentTarget.value] ?? '')}>
                <option value="value">USD</option>
                <option value="margin">{tl('Margin')} · USD</option>
                <option value="coin">{coin()}</option>
              </select>
            </Show>
          </label>
          <label class="om-field">
            <span>SL %</span>
            <input class="om-input num" inputmode="decimal" value={sl()} onInput={(e) => (setSl(e.currentTarget.value), setNo(''))} />
          </label>
          <p class={no() ? 'warn' : 'dim'} role="status">{no() || (boxOk(draft()) ? say(draft()) : tl('A size and how far its stop is from the entry'))}</p>
          <div class="om-box-acts">
            <Show when={editing()! < boxes().length}>
              <button class="tb bear" onClick={drop}>
                <span>{tl('Delete')}</span>
              </button>
            </Show>
            <span class="spacer" />
            <button class="tb" onClick={() => setEditing(null)}>
              <span>{tl('Cancel')}</span>
            </button>
            <button class="om-box-save" onClick={save}>
              <span>{tl('Save')}</span>
            </button>
          </div>
        </div>
      </Show>
    </>
  );
}
