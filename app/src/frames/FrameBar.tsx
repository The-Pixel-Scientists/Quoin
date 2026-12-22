// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The bar over the pages in Expert mode (issue #34): switch arranging on,
// add a frame, and give the chosen one an exact place, size, turn and
// layer. All of it works from the keyboard.

import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Icon } from '../ui/icons.tsx';
import type { Arranged } from './ArrangeLayer.tsx';
import { mmText, tidyAngle, toPt } from './geometry.ts';
import type { Box } from './geometry.ts';

export type LayerStep = 'forward' | 'backward' | 'front' | 'back';

export function FrameBar({ on, setOn, snap, setSnap, chosen, layers, next, nexts, overs, busy, onAdd, onPlace, onLayer, onRemove, onWrite, onRunOn, onUnlink }: {
  on: boolean;
  setOn: (on: boolean) => void;
  snap: boolean;
  setSnap: (on: boolean) => void;
  chosen: Arranged | null;
  /** How many frames on the chosen one's page are drawn under and over it. */
  layers: { under: number; over: number };
  /** The frame the chosen one's text runs on into (issue #39), or null. */
  next: number | null;
  /** The frames it could run on into, the present one among them. */
  nexts: { index: number; label: string }[];
  /** How many frames hold more text than fits. */
  overs: number;
  busy: boolean;
  onAdd: () => void;
  onPlace: (box: Box) => void;
  onLayer: (step: LayerStep) => void;
  onRemove: () => void;
  onWrite: () => void;
  onRunOn: (index: number | null) => void;
  onUnlink: () => void;
}) {
  const movable = chosen?.frame.movable ?? false;
  const box = movable ? chosen!.box : null;
  const set = (change: Partial<Box>) => chosen && onPlace({ ...chosen.box, ...change });
  return (
    <div role="toolbar" aria-label="Frames" className="flex flex-wrap items-center gap-x-1 gap-y-1.5 border-b border-divider bg-surface px-4 py-1.5 text-ink">
      <Button variant="quiet" aria-pressed={on} onClick={() => setOn(!on)} className={on ? 'bg-accent-soft font-semibold' : undefined} title={on ? 'Go back to clicking on words to find them' : 'Drag, size and turn boxes anywhere on the page'}>
        Arrange frames
      </Button>
      {!on && overs > 0 && <span className="px-2 text-sm text-muted">{overs === 1 ? 'The text doesn’t fit in one frame.' : `The text doesn’t fit in ${overs} frames.`}</span>}
      {on && (
        <>
          <Button variant="quiet" onClick={onAdd} disabled={busy} title="Or drag on an empty part of a page to draw one">
            <Icon name="plus" />
            Add frame
          </Button>
          <label className="flex items-center gap-1.5 px-2 text-sm">
            <input type="checkbox" checked={snap} onChange={(e) => setSnap(e.target.checked)} />
            Snap to grid
          </label>
          {/* Always here while arranging, so choosing a frame never moves the page under the pointer. */}
          <div role="group" aria-label="Chosen frame" className="flex basis-full flex-wrap items-center gap-x-2 gap-y-1.5">
            <Measure label="Across" unit="mm" value={box && mmText(box.x)} onSet={(v) => set({ x: toPt(v) })} />
            <Measure label="Down" unit="mm" value={box && mmText(box.y)} onSet={(v) => set({ y: toPt(v) })} />
            <Measure label="Width" unit="mm" least={1} value={box && mmText(box.width)} onSet={(v) => set({ width: toPt(v) })} />
            <Measure label="Height" unit="mm" least={1} value={box && mmText(box.height)} onSet={(v) => set({ height: toPt(v) })} />
            <Measure label="Turn" unit="°" value={box && String(box.rotate)} onSet={(v) => set({ rotate: tidyAngle(v) })} />
            <label className="flex items-center gap-1 text-sm">
              <span className="text-muted">Text runs on into</span>
              <select
                value={next ?? ''}
                disabled={!movable || nexts.length === 0}
                onChange={(e) => onRunOn(e.target.value === '' ? null : Number(e.target.value))}
                className="max-w-56 rounded-md border border-divider bg-surface px-1.5 py-1 disabled:opacity-50"
              >
                <option value="">Nothing</option>
                {nexts.map((n) => (
                  <option key={n.index} value={n.index}>
                    {n.label}
                  </option>
                ))}
              </select>
            </label>
            <span className="flex flex-wrap items-center">
              <Small onClick={() => onLayer('front')} disabled={!movable || layers.over === 0}>
                To front
              </Small>
              <Small onClick={() => onLayer('forward')} disabled={!movable || layers.over === 0}>
                Forward
              </Small>
              <Small onClick={() => onLayer('backward')} disabled={!movable || layers.under === 0}>
                Backward
              </Small>
              <Small onClick={() => onLayer('back')} disabled={!movable || layers.under === 0}>
                To back
              </Small>
              <Small onClick={onUnlink} disabled={!movable || !chosen?.chain}>
                Unlink
              </Small>
              <Small onClick={onWrite} disabled={!chosen}>
                Edit words
              </Small>
              <Small onClick={onRemove} disabled={!movable}>
                Delete frame
              </Small>
            </span>
            <p role="status" className="basis-full text-sm text-muted">
              {!chosen
                ? 'Choose a frame, or drag on an empty part of a page to draw one.'
                : chosen.frame.over
                  ? 'The text doesn’t fit. Make the frame larger, or run the text on into another frame.'
                  : movable
                    ? 'Arrow keys move it 1 mm, with Shift 10 mm, with Alt 0.1 mm.'
                    : 'Code sets this frame’s place. Change it in the Typst view.'}
            </p>
          </div>
        </>
      )}
    </div>
  );
}

function Small({ onClick, disabled, children }: { onClick: () => void; disabled?: boolean; children: ReactNode }) {
  return (
    <button type="button" onClick={onClick} disabled={disabled} className="min-h-6 rounded-sm px-2 py-1 text-sm text-accent hover:bg-accent-soft disabled:cursor-not-allowed disabled:opacity-50">
      {children}
    </button>
  );
}

/** One exact value. It is used on Enter, on leaving the box, or on a step up or down. */
function Measure({ label, unit, value: given, least, onSet }: { label: string; unit: string; /** Null when there is nothing to measure. */ value: string | null; least?: number; onSet: (value: number) => void }) {
  const value = given ?? '';
  const [typed, setTyped] = useState(value);
  useEffect(() => setTyped(value), [value]);
  const use = (text: string) => {
    // A comma is a decimal point in much of Europe.
    const n = Number(text.trim().replace(',', '.'));
    if (text.trim() === '' || !Number.isFinite(n) || Math.abs(n) > 5000 || (least !== undefined && n < least)) {
      setTyped(value);
      return;
    }
    if (n !== Number(value)) onSet(n);
    else setTyped(value);
  };
  return (
    <label className="flex items-center gap-1 text-sm">
      <span className="text-muted">{label}</span>
      <input
        type="text"
        inputMode="decimal"
        value={typed}
        disabled={given === null}
        onChange={(e) => setTyped(e.target.value)}
        onBlur={() => use(typed)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') use(typed);
          else if (e.key === 'Escape') setTyped(value);
          else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
            e.preventDefault();
            const n = Number(typed.replace(',', '.'));
            if (!Number.isFinite(n)) return;
            const next = String(Math.round((n + (e.key === 'ArrowUp' ? 1 : -1) * (e.shiftKey ? 10 : 1)) * 100) / 100);
            setTyped(next);
            use(next);
          }
        }}
        className="w-16 rounded-md border border-divider bg-surface px-1.5 py-1 text-right tabular-nums disabled:opacity-50"
      />
      <span className="text-muted">{unit}</span>
    </label>
  );
}
