// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The bar over the pages in Expert mode (issue #34): switch arranging on,
// add a frame, and give the chosen one an exact place, size, turn and
// layer. All of it works from the keyboard.

import { createContext, useContext, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { Icon } from '../ui/icons.tsx';
import type { FrameLook } from '../app/backend.ts';
import type { Arranged } from './ArrangeLayer.tsx';
import { mmText, tidyAngle, toPt } from './geometry.ts';
import type { Box } from './geometry.ts';
import { cleanColour } from '../template/look.ts';
import type { LookChange } from './useArrange.ts';

export type LayerStep = 'forward' | 'backward' | 'front' | 'back';

export function FrameBar({ on, setOn, snap, setSnap, chosen, layers, next, nexts, overs, busy, onAdd, onPlace, onLayer, onDress, onPicture, onRemove, onWrite, onRunOn, onUnlink }: {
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
  onDress: (look: LookChange) => void;
  /** Asks about the picture in the chosen frame. Missing where files cannot be added. */
  onPicture?: (() => void) | undefined;
  onRemove: () => void;
  onWrite: () => void;
  onRunOn: (index: number | null) => void;
  onUnlink: () => void;
}) {
  const movable = chosen?.frame.movable ?? false;
  /** The boxes for how it is drawn stay away until asked for, so the page keeps its height (#218). */
  const [dressing, setDressing] = useState(false);
  const box = movable ? chosen!.box : null;
  const look = movable ? (chosen!.frame.look ?? PLAIN) : null;
  const lineSet = chosen?.frame.plainLine === false;
  const cornersSet = chosen?.frame.plainCorners === false;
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
          <Chosen.Provider value={chosen?.index ?? null}>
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
                <Small onClick={() => setDressing(!dressing)} pressed={dressing}>
                  Colour and shape
                </Small>
              </span>
              {dressing && (
                <span role="group" aria-label="How it is drawn" className="flex basis-full flex-wrap items-center gap-x-2 gap-y-1.5">
                  <label className="flex items-center gap-1 text-sm">
                    <span className="text-muted">Shape</span>
                    <select value={look?.ellipse ? 'ellipse' : 'rectangle'} disabled={!look} onChange={(e) => onDress({ ellipse: e.target.value === 'ellipse' })} className="rounded-md border border-divider bg-surface px-1.5 py-1 disabled:opacity-50">
                      <option value="rectangle">Rectangle</option>
                      <option value="ellipse">Ellipse</option>
                    </select>
                  </label>
                  <ColourBox label="Fill" value={look && (look.fill ?? '')} onSet={(fill) => onDress({ fill: fill ?? 'none' })} />
                  {/* Only the half that changes is sent, and the shell gives a new line the other. */}
                  <ColourBox label="Line" locked={lineSet} value={look && (look.border ?? '')} onSet={(colour) => onDress({ border: colour ? { colour } : { width: 0 } })} />
                  <Measure label="Line width" unit="pt" least={0} locked={lineSet} value={look && String(Math.round(look.borderWidth * 100) / 100)} onSet={(width) => onDress({ border: { width } })} />
                  <Measure label="Round corners" unit="mm" least={0} locked={cornersSet} value={look && !look.ellipse ? mmText(look.radius) : null} onSet={(v) => onDress({ radius: toPt(v) })} />
                  <Measure label="Space inside" unit="mm" least={0} value={look && mmText(look.inset)} onSet={(v) => onDress({ inset: toPt(v) })} />
                  {onPicture && (
                    <Small onClick={onPicture} disabled={busy || !look || !(chosen!.frame.picture || (chosen!.frame.empty && !chosen!.chain))}>
                      {chosen?.frame.picture ? 'Change picture' : 'Add picture'}
                    </Small>
  
              )}
              </span>
              )}
              <p role="status" className="basis-full text-sm text-muted">
                {!chosen
                  ? 'Choose a frame, or drag on an empty part of a page to draw one.'
                  : chosen.frame.over
                    ? 'The text doesn’t fit. Make the frame larger, or run the text on into another frame.'
                    : movable
                      ? `Arrow keys move it 1 mm, with Shift 10 mm, with Alt 0.1 mm.${lineSet || cornersSet ? ` Code sets its ${lineSet ? 'line' : 'corners'}${lineSet && cornersSet ? ' and corners' : ''}. Change that in the Typst view.` : ''}`
                      : 'Code sets this frame’s place. Change it in the Typst view.'}
              </p>
            </div>
          </Chosen.Provider>
        </>
      )}
    </div>
  );
}

/** A frame as it is until something is said about how to draw it. */
const PLAIN: FrameLook = { borderWidth: 0, radius: 0, inset: 0, ellipse: false };

/** The frame that the boxes are about, by its place among them all. */
const Chosen = createContext<number | null>(null);

/**
 * Something typed for one frame belongs to it, though another is chosen
 * before the box is left. `use` is what leaving the box does, and `reset`
 * shows the value of the frame chosen now.
 */
function useOwnFrame(use: () => void, reset: () => void) {
  const frame = useContext(Chosen);
  const last = useRef({ frame, use });
  useLayoutEffect(() => {
    const before = last.current;
    last.current = { frame, use };
    if (before.frame === frame) return;
    before.use();
    reset();
  });
}

/** A colour, picked or typed. An empty box is none. */
function ColourBox({ label, value: given, locked = false, onSet }: { label: string; /** Only the source can change it. */ locked?: boolean; /** `#rrggbb`, empty for none, `other` for one Quoin cannot show, or null when there is nothing to colour. */ value: string | null; onSet: (colour: string | null) => void }) {
  const value = given === 'other' ? '' : (given ?? '');
  const [typed, setTyped] = useState(value);
  useEffect(() => setTyped(value), [value]);
  const sent = useSent(value, typed);
  const latest = useRef(onSet);
  latest.current = onSet;
  const picker = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const el = picker.current;
    if (!el) return;
    // React's change event comes with every step of the pointer over the
    // picker. The browser's own comes once, so a colour is one undo.
    const pick = () => latest.current(el.value);
    el.addEventListener('change', pick);
    return () => el.removeEventListener('change', pick);
  }, []);
  useEffect(() => {
    if (picker.current) picker.current.value = cleanColour(value) ?? '#ffffff';
  }, [value]);
  const use = () => {
    const colour = cleanColour(typed);
    if (typed.trim() !== '' && colour === null) return setTyped(value);
    if (typed === sent.current) return;
    if (colour === (value === '' ? null : value)) return setTyped(value);
    sent.current = typed;
    onSet(colour);
  };
  useOwnFrame(use, () => {
    sent.current = null;
    setTyped(value);
  });
  const off = given === null || locked;
  return (
    <span className="flex items-center gap-1 text-sm">
      <label className="flex items-center gap-1">
        <span className="text-muted">{label}</span>
        <input
          type="text"
          value={typed}
          placeholder={given === 'other' ? 'Other' : 'None'}
          spellCheck={false}
          autoComplete="off"
          disabled={off}
          title="Six digits or letters a to f, such as #12263a. Empty for none."
          onChange={(e) => setTyped(e.target.value)}
          onBlur={use}
          onKeyDown={(e) => {
            if (e.key === 'Enter') use();
            else if (e.key === 'Escape') setTyped(value);
          }}
          className="w-20 rounded-md border border-divider bg-surface px-1.5 py-1 font-mono disabled:opacity-50"
        />
      </label>
      <input ref={picker} type="color" aria-label={`Pick a colour for the ${label.toLowerCase()}`} defaultValue="#ffffff" disabled={off} className="size-7 cursor-pointer rounded-md border border-edge bg-surface p-0.5 disabled:cursor-not-allowed disabled:opacity-50" />
    </span>
  );
}

function Small({ onClick, disabled, pressed, children }: { onClick: () => void; disabled?: boolean; /** For one that opens something. */ pressed?: boolean; children: ReactNode }) {
  return (
    <button type="button" onClick={onClick} disabled={disabled} aria-expanded={pressed} className={cx('min-h-6 rounded-sm px-2 py-1 text-sm text-accent hover:bg-accent-soft disabled:cursor-not-allowed disabled:opacity-50', pressed && 'bg-accent-soft')}>
      {children}
    </button>
  );
}

/**
 * What was last sent from a box, until something else is typed or the pages
 * come back with it: leaving the box after Enter is not a second edit.
 */
function useSent(value: string, typed: string) {
  const sent = useRef<string | null>(null);
  useEffect(() => {
    sent.current = null;
  }, [value]);
  if (sent.current !== null && typed !== sent.current) sent.current = null;
  return sent;
}

/** One exact value. It is used on Enter, on leaving the box, or on a step up or down. */
function Measure({ label, unit, value: given, least, locked = false, onSet }: { label: string; /** Only the source can change it. */ locked?: boolean; unit: string; /** Null when there is nothing to measure. */ value: string | null; least?: number; onSet: (value: number) => void }) {
  const value = given ?? '';
  const [typed, setTyped] = useState(value);
  useEffect(() => setTyped(value), [value]);
  const sent = useSent(value, typed);
  const use = (text: string) => {
    // A comma is a decimal point in much of Europe.
    const n = Number(text.trim().replace(',', '.'));
    if (text.trim() === '' || !Number.isFinite(n) || Math.abs(n) > 5000 || (least !== undefined && n < least)) {
      setTyped(value);
      return;
    }
    if (text === sent.current) return;
    if (n === Number(value)) return setTyped(value);
    sent.current = text;
    onSet(n);
  };
  useOwnFrame(
    () => use(typed),
    () => {
      sent.current = null;
      setTyped(value);
    },
  );
  return (
    <label className="flex items-center gap-1 text-sm">
      <span className="text-muted">{label}</span>
      <input
        type="text"
        inputMode="decimal"
        value={typed}
        disabled={given === null || locked}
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
