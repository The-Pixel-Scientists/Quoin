// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The Slots panel (issue #31): the places the document's template has for
// things, in the template's order, with what is in each. Drop writing or a
// picture on one to put it there. Everything dragging does, a button does
// too: open the slot and type, move what is selected, or choose a picture.

import { useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { hasFiles } from '../app/drops.ts';
import type { Slot } from '../editor/visual/model.ts';

export interface SlotActions {
  /** Puts the cursor in the slot, on a new line if it is empty. */
  open: (name: string) => void;
  /** Moves what is selected in the writing into the slot. */
  move: (name: string) => void;
  /** Asks for a picture and puts it in the slot; missing where there is nothing to ask. */
  picture?: (name: string) => void;
  /** Something was dropped on the slot. */
  drop: (name: string, data: DataTransfer) => void;
}

function SlotCard({ slot, main, actions }: { slot: Slot; main: string; actions: SlotActions }) {
  const [over, setOver] = useState(false);
  const hint = !slot.declared ? `Not in this template. What it holds goes in ${main}.` : slot.hint;
  return (
    <li
      aria-label={slot.label}
      data-slot-card={slot.name}
      onDragOver={(e) => {
        e.preventDefault();
        e.dataTransfer.dropEffect = hasFiles(e.dataTransfer) ? 'copy' : 'move';
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setOver(false);
        actions.drop(slot.name, e.dataTransfer);
      }}
      className={cx('flex flex-col gap-1 rounded-md border p-2', slot.empty ? 'border-dashed border-edge' : 'border-divider bg-surface', over && 'bg-accent-soft ring-2 ring-accent')}
    >
      <button type="button" onClick={() => actions.open(slot.name)} className="flex min-h-target flex-col items-start rounded-sm px-1 text-left text-sm hover:bg-sunken">
        <span className="font-semibold">
          {slot.label}
          {slot.empty && <span className="font-normal text-muted"> (empty)</span>}
        </span>
        {!slot.empty && slot.text && <span className="line-clamp-2">{slot.text}</span>}
        {!slot.empty && !slot.text && <span className="text-muted">{slot.kind === 'picture' ? 'A picture' : 'A picture or something else without words'}</span>}
        {(slot.empty || !slot.declared) && hint && <span className="text-muted">{hint}</span>}
      </button>
      <div className="flex flex-wrap gap-1">
        <Button variant="quiet" aria-label={`Move the selection to ${slot.label}`} onClick={() => actions.move(slot.name)}>
          Move selection here
        </Button>
        {actions.picture && slot.kind !== 'line' && (
          <Button variant="quiet" aria-label={`Add a picture to ${slot.label}`} onClick={() => actions.picture!(slot.name)}>
            Add picture…
          </Button>
        )}
      </div>
    </li>
  );
}

export function SlotsPanel({ slots, actions, elsewhere }: { slots: readonly Slot[]; actions: SlotActions; elsewhere?: { why: string; label: string; go: () => void } | undefined }) {
  const main = slots.find((s) => s.main)?.label ?? 'the main slot';
  return (
    <section aria-labelledby="slots-heading" className="flex min-h-0 flex-col">
      <h2 id="slots-heading" className="px-4 pt-3 pb-1.5 text-xs font-semibold tracking-wide text-muted uppercase">
        Slots
      </h2>
      {elsewhere ? (
        <div className="flex flex-col items-start gap-2 px-4 text-sm text-muted">
          <p>{elsewhere.why}</p>
          <Button onClick={elsewhere.go}>{elsewhere.label}</Button>
        </div>
      ) : slots.length === 0 ? (
        <p className="px-4 text-sm text-muted">This document has no template, so it has no slots. A new document made from any template except Plain does.</p>
      ) : (
        <>
          <p className="px-4 pb-2 text-sm text-muted">Drag writing or a picture onto a slot, or use its buttons.</p>
          <ul className="flex min-h-0 flex-col gap-2 overflow-y-auto px-3 pt-0.5 pb-3">
            {slots.map((s) => (
              <SlotCard key={s.name} slot={s} main={main} actions={actions} />
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
