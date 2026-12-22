// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The layer over one page while arranging frames (issue #34): an outline
// for each frame, handles on the chosen one, guides and the grid. A drag
// moves only the outline; the page is drawn again when it is let go, as one
// edit and so one undo. Everything a pointer does here has a key or a box
// in the bar above (FrameBar.tsx).

import { useEffect, useRef, useState } from 'react';
import type { KeyboardEvent, PointerEvent } from 'react';

import { cx } from '../fairfold/cx.ts';
import type { PlacedFrame } from '../app/backend.ts';
import { HANDLES, SMALLEST, boxBetween, columnEdges, lineTops, linesOn, mmText, moveBox, rowEdges, sizeBox, toPt, turnBox } from './geometry.ts';
import type { Box, Handle, PageGrid } from './geometry.ts';

/** How near, in CSS pixels, an edge comes to a line before it snaps. */
const REACH_PX = 6;
/** How far a press must travel, in CSS pixels, before it is a drag. */
const DRAG_PX = 4;
/** Arrow keys move a frame this many millimetres: plain, with Shift, with Alt. */
export const NUDGE_MM = { plain: 1, shift: 10, alt: 0.1 } as const;

type Doing =
  | { kind: 'move'; frame: number; startX: number; startY: number }
  | { kind: 'size'; frame: number; handle: Handle; startX: number; startY: number }
  | { kind: 'turn'; frame: number }
  | { kind: 'draw'; startX: number; startY: number };

export interface ArrangeActions {
  /** Chooses the frame at this index in the document's list, or none. */
  choose: (index: number | null) => void;
  /** Puts the frame at `index` in a new place, once a drag ends. */
  place: (index: number, box: Box) => void;
  /** Moves the frame at `index` a little; many in a row are one edit. */
  nudge: (index: number, dx: number, dy: number) => void;
  /** The frame at `index` was let go over another page. */
  send: (index: number, page: number, box: Box) => void;
  /** A new frame was drawn on `page`. */
  draw: (page: number, box: Box) => void;
  remove: (index: number) => void;
  /** Puts the cursor in the frame's words. */
  write: (index: number) => void;
  undo: (redo: boolean) => void;
}

export interface Arranged {
  /** Its place in the document's list of frames. */
  index: number;
  frame: PlacedFrame;
  /** Where it is now, or is about to be. */
  box: Box;
  /** The start of its words, or "empty". */
  words: string;
  /** Its place in a chain of linked frames, from 1, and how long that is (issue #39). */
  chain: { at: number; of: number } | null;
}

export function ArrangeLayer({ page, frames, chosen, grid, snap, scale, busy, actions }: { page: number; frames: Arranged[]; chosen: number | null; grid: PageGrid; snap: boolean; scale: number; busy: boolean; actions: ArrangeActions }) {
  const layer = useRef<HTMLDivElement>(null);
  const [doing, setDoing] = useState<Doing | null>(null);
  /** The box under the pointer and the lines it snapped to, while dragging. */
  const [live, setLive] = useState<{ box: Box; x: number | null; y: number | null } | null>(null);

  // Escape lets go of a drag and leaves the frame where it was.
  useEffect(() => {
    if (!doing) return;
    const stop = (e: globalThis.KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopPropagation();
      setDoing(null);
      setLive(null);
    };
    window.addEventListener('keydown', stop, true);
    return () => window.removeEventListener('keydown', stop, true);
  }, [doing]);

  /** The pointer in points on this page. */
  const at = (e: PointerEvent) => {
    const box = layer.current!.getBoundingClientRect();
    return { x: (e.clientX - box.left) / scale, y: (e.clientY - box.top) / scale };
  };

  const begin = (e: PointerEvent, next: Doing) => {
    if (e.button !== 0 || busy) return;
    e.stopPropagation();
    // The layer keeps the pointer, so a drag may leave the page.
    layer.current?.setPointerCapture?.(e.pointerId);
    setDoing(next);
    setLive(null);
  };

  const onMove = (e: PointerEvent) => {
    if (!doing) return;
    const p = at(e);
    const free = !snap || e.altKey;
    const reach = REACH_PX / scale;
    if (doing.kind === 'draw') {
      if (!live && Math.hypot(p.x - doing.startX, p.y - doing.startY) * scale < DRAG_PX) return;
      const lines = free ? null : linesOn(grid, frames.map((f) => f.box));
      const box = boxBetween(doing.startX, doing.startY, p.x, p.y);
      const handle: Handle = { id: '', x: p.x < doing.startX ? -1 : 1, y: p.y < doing.startY ? -1 : 1 };
      setLive(box.width > 0 && box.height > 0 ? sizeBox(box, handle, 0, 0, lines, reach) : { box, x: null, y: null });
      return;
    }
    const item = frames.find((f) => f.index === doing.frame);
    if (!item) return;
    if (doing.kind === 'turn') {
      setLive({ box: turnBox(item.box, p.x, p.y, !e.altKey), x: null, y: null });
      return;
    }
    const dx = p.x - doing.startX;
    const dy = p.y - doing.startY;
    if (!live && Math.hypot(dx, dy) * scale < DRAG_PX) return;
    const lines = free ? null : linesOn(grid, frames.filter((f) => f !== item).map((f) => f.box));
    setLive(doing.kind === 'move' ? moveBox(item.box, dx, dy, lines, reach) : sizeBox(item.box, doing.handle, dx, dy, lines, reach));
  };

  const onUp = (e: PointerEvent) => {
    if (!doing) return;
    const done = doing;
    const box = live?.box;
    setDoing(null);
    setLive(null);
    if (!box) {
      // A press on the bare page lets go of the chosen frame.
      if (done.kind === 'draw') actions.choose(null);
      return;
    }
    if (done.kind === 'draw') {
      if (box.width >= SMALLEST && box.height >= SMALLEST) actions.draw(page, box);
      return;
    }
    if (done.kind === 'move') {
      const over = pageUnder(e.clientX, e.clientY);
      if (over && over.page !== page) {
        const here = layer.current!.getBoundingClientRect();
        actions.send(done.frame, over.page, { ...box, x: box.x + (here.left - over.box.left) / scale, y: box.y + (here.top - over.box.top) / scale });
        return;
      }
    }
    actions.place(done.frame, box);
  };

  const onKey = (e: KeyboardEvent, item: Arranged) => {
    if (e.target !== e.currentTarget) return;
    const step = toPt(e.altKey ? NUDGE_MM.alt : e.shiftKey ? NUDGE_MM.shift : NUDGE_MM.plain);
    const arrows: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
    const arrow = arrows[e.key];
    const mod = e.ctrlKey || e.metaKey;
    if (arrow && !mod) {
      if (item.frame.movable) actions.nudge(item.index, ...arrow);
    } else if (e.key === 'Enter') actions.write(item.index);
    else if ((e.key === 'Delete' || e.key === 'Backspace') && item.frame.movable) actions.remove(item.index);
    else if (e.key === 'Escape') actions.choose(null);
    else if (mod && e.key.toLowerCase() === 'z') actions.undo(e.shiftKey);
    else if (mod && e.key.toLowerCase() === 'y') actions.undo(true);
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  const px = (n: number) => n * scale;
  const place = (b: Box) => ({ left: px(b.x), top: px(b.y), width: px(b.width), height: px(b.height), transform: b.rotate ? `rotate(${b.rotate}deg)` : undefined });

  return (
    <div
      ref={layer}
      data-arrange={page}
      className="q-frames absolute inset-0 touch-none"
      onPointerDown={(e) => {
        const p = at(e);
        begin(e, { kind: 'draw', startX: p.x, startY: p.y });
      }}
      onPointerMove={onMove}
      onPointerUp={onUp}
      onPointerCancel={() => {
        setDoing(null);
        setLive(null);
      }}
    >
      {snap && grid.sure && <GridLines grid={grid} scale={scale} />}
      <ul aria-label={`Frames on page ${page + 1}`} className="contents">
        {frames.map((item, order) => {
          const on = item.index === chosen;
          const dragged = doing && doing.kind !== 'draw' && doing.frame === item.index ? live : null;
          const box = dragged?.box ?? item.box;
          return (
            <li key={item.index} className="contents">
              <div className="absolute" style={place(box)}>
                <button
                  type="button"
                  data-frame={item.index}
                  aria-pressed={on}
                  aria-label={`Frame ${order + 1}, ${item.words}. ${mmText(box.x)} mm across, ${mmText(box.y)} mm down, ${mmText(box.width)} by ${mmText(box.height)} mm${box.rotate ? `, turned ${box.rotate} degrees` : ''}${item.chain ? `. Linked, ${item.chain.at} of ${item.chain.of}` : ''}${item.frame.over ? '. The text doesn’t fit' : ''}${item.frame.movable ? '' : '. Set by code'}`}
                  title={item.frame.movable ? undefined : 'Code sets this frame’s place, so it is changed in the Typst view.'}
                  className={cx('q-frame-box absolute inset-0', on && 'q-frame-on', item.frame.movable ? 'cursor-move' : 'cursor-default')}
                  onFocus={() => {
                    if (!on) actions.choose(item.index);
                  }}
                  onKeyDown={(e) => onKey(e, item)}
                  onDoubleClick={() => actions.write(item.index)}
                  onPointerDown={(e) => {
                    const p = at(e);
                    if (!on) actions.choose(item.index);
                    if (item.frame.movable) begin(e, { kind: 'move', frame: item.index, startX: p.x, startY: p.y });
                    else e.stopPropagation();
                  }}
                />
                {item.chain && (
                  <span aria-hidden="true" className="q-frame-chain">
                    {item.chain.at} of {item.chain.of}
                  </span>
                )}
                {item.frame.over && (
                  <span aria-hidden="true" className="q-frame-over">
                    Text doesn’t fit
                  </span>
                )}
                {on && item.frame.movable && (
                  <>
                    {/* Handles are for the pointer; the bar's boxes do the same from the keyboard. */}
                    {HANDLES.map((h) => (
                      <span
                        key={h.id}
                        aria-hidden="true"
                        data-handle={h.id}
                        className="q-frame-handle"
                        style={{ left: `${(h.x + 1) * 50}%`, top: `${(h.y + 1) * 50}%`, cursor: cursorFor(h, box.rotate) }}
                        onPointerDown={(e) => {
                          const p = at(e);
                          begin(e, { kind: 'size', frame: item.index, handle: h, startX: p.x, startY: p.y });
                        }}
                      />
                    ))}
                    <span aria-hidden="true" data-handle="turn" className="q-frame-turn" onPointerDown={(e) => begin(e, { kind: 'turn', frame: item.index })} />
                  </>
                )}
              </div>
            </li>
          );
        })}
      </ul>
      {live && doing?.kind === 'draw' && <div aria-hidden="true" className="q-frame-box q-frame-on pointer-events-none absolute" style={place(live.box)} />}
      {live && live.x !== null && <div aria-hidden="true" data-guide="x" className="q-guide absolute inset-y-0 w-px" style={{ left: px(live.x) }} />}
      {live && live.y !== null && <div aria-hidden="true" data-guide="y" className="q-guide absolute inset-x-0 h-px" style={{ top: px(live.y) }} />}
      {live && (
        <div aria-hidden="true" className="q-frame-size pointer-events-none absolute" style={{ left: px(live.box.x), top: px(live.box.y + live.box.height) + 6 }}>
          {doing?.kind === 'turn' ? `${live.box.rotate}°` : doing?.kind === 'move' ? `${mmText(live.box.x)}, ${mmText(live.box.y)} mm` : `${mmText(live.box.width)} × ${mmText(live.box.height)} mm`}
        </div>
      )}
    </div>
  );
}

/** The page drawn at a point of the window, if any. */
function pageUnder(x: number, y: number): { page: number; box: DOMRect } | null {
  for (const el of document.querySelectorAll<HTMLElement>('.quoin-page[data-page]')) {
    const box = el.getBoundingClientRect();
    if (x >= box.left && x < box.right && y >= box.top && y < box.bottom) return { page: Number(el.dataset['page']), box };
  }
  return null;
}

/** The arrow for a handle, turned with the frame. */
function cursorFor(h: Handle, rotate: number): string {
  const names = ['ns-resize', 'nesw-resize', 'ew-resize', 'nwse-resize'];
  const angle = (Math.atan2(h.x, -h.y) * 180) / Math.PI + rotate;
  return names[((Math.round(angle / 45) % 4) + 4) % 4]!;
}

/** Columns, rows or lines of text, faint, for the eye to line things up by. */
function GridLines({ grid, scale }: { grid: PageGrid; scale: number }) {
  const { margins: m } = grid;
  const down = grid.height - m.top - m.bottom;
  const across = grid.width - m.left - m.right;
  if (down <= 0 || across <= 0) return null;
  return (
    <svg aria-hidden="true" data-grid className="q-grid pointer-events-none absolute inset-0 size-full" viewBox={`0 0 ${grid.width} ${grid.height}`}>
      {columnEdges(grid).map(([a, b]) => (
        <rect key={a} x={a} y={m.top} width={b - a} height={down} className="q-grid-column" />
      ))}
      {grid.rows > 0
        ? rowEdges(grid).map(([a, b]) => <rect key={a} x={m.left} y={a} width={across} height={b - a} className="q-grid-row" strokeWidth={0.75 / scale} />)
        : lineTops(grid).map((y) => <line key={y} x1={m.left} x2={grid.width - m.right} y1={y} y2={y} className="q-grid-line" strokeWidth={0.75 / scale} />)}
      <rect x={m.left} y={m.top} width={across} height={down} className="q-grid-margin" strokeWidth={1 / scale} />
    </svg>
  );
}
