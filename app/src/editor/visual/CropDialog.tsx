// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Crops a picture (issue #410). The part to keep is dragged on the picture,
// or given as numbers. It can be kept square, or cut to a circle (issue
// #508), as for a photo of someone. The shell makes a new file of it, and the whole
// picture stays beside that one to go back to.

import { useEffect, useRef, useState, type PointerEvent } from 'react';

import type { Backend } from '../../app/backend.ts';
import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../../ui/DialogBody.tsx';
import { onEnter } from '../../ui/onEnter.ts';
import type { Edit, Picture } from './model.ts';
import { kindOf } from './pictures.ts';

/** What is cut off each side, in per cent of the width or the height. */
type Cut = Record<Edge, number>;
type Edge = 'left' | 'top' | 'right' | 'bottom';

const NOTHING: Cut = { left: 0, top: 0, right: 0, bottom: 0 };
const EDGES: readonly [Edge, string, Edge][] = [
  ['left', 'Left', 'right'],
  ['right', 'Right', 'left'],
  ['top', 'Top', 'bottom'],
  ['bottom', 'Bottom', 'top'],
];
/** The least of a side that is left, in per cent. */
const LEAST = 2;
const HANDLES: readonly Edge[][] = [['left', 'top'], ['top'], ['right', 'top'], ['right'], ['right', 'bottom'], ['bottom'], ['left', 'bottom'], ['left']];

const within = (n: number, most: number) => Math.min(Math.max(n, 0), most);
const tenths = (n: number) => Math.round(n * 10) / 10;

/** The width that keeps what is left of a picture as large as it was, at `share` of its dots across. */
export function widthAfter(width: string, share: number): string {
  const [, number = '', unit = ''] = /^([\d.]+)(%|cm|mm|in|pt)$/.exec(width) ?? [];
  const next = Number(number) * share;
  if (unit === '' || !(next > 0)) return width;
  return `${Math.max(tenths(unit === '%' ? Math.min(next, 100) : next), 0.1)}${unit}`;
}

/** What is left: as it is dragged, or with sides that are the same length, all of it or the circle in it. */
type Shape = 'free' | 'square' | 'circle';
const SHAPES: readonly [Shape, string][] = [
  ['free', 'Any shape'],
  ['square', 'Square'],
  ['circle', 'Circle'],
];

/** `cut` with sides of the same length on a picture of `wide` by `high`, after `moved` edges changed. The ones across from those stay where they are. */
export function squared(cut: Cut, moved: readonly Edge[], wide: number, high: number): Cut {
  const share = { x: wide / 100, y: high / 100 };
  const w = (100 - cut.left - cut.right) * share.x;
  const h = (100 - cut.top - cut.bottom) * share.y;
  const x = moved.find((e) => e === 'left' || e === 'right');
  const y = moved.find((e) => e === 'top' || e === 'bottom');
  const middle = { x: (cut.left + (100 - cut.left - cut.right) / 2) * share.x, y: (cut.top + (100 - cut.top - cut.bottom) / 2) * share.y };
  const room = [
    x === undefined ? 2 * Math.min(middle.x, wide - middle.x) : wide - cut[x === 'left' ? 'right' : 'left'] * share.x,
    y === undefined ? 2 * Math.min(middle.y, high - middle.y) : high - cut[y === 'top' ? 'bottom' : 'top'] * share.y,
  ];
  const wanted = x && y ? Math.max(w, h) : x ? w : y ? h : Math.min(w, h);
  const side = Math.min(wanted, ...room);
  const from = {
    x: x === undefined ? middle.x - side / 2 : x === 'left' ? wide - cut.right * share.x - side : cut.left * share.x,
    y: y === undefined ? middle.y - side / 2 : y === 'top' ? high - cut.bottom * share.y - side : cut.top * share.y,
  };
  const most = (n: number) => within(n, 100 - LEAST);
  return { left: most(from.x / share.x), top: most(from.y / share.y), right: most(100 - (from.x + side) / share.x), bottom: most(100 - (from.y + side) / share.y) };
}

interface Props {
  picture: Picture | null;
  /** The picture as it is in the writing. */
  url: string | undefined;
  /** The file it is in. */
  file: string | null;
  backend: Pick<Backend, 'picture' | 'cropPicture' | 'wholePicture' | 'takeBack'>;
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
}

export function CropDialog({ picture, url, file, backend, apply, onClose }: Props) {
  const [cut, setCut] = useState(NOTHING);
  const [shape, setShape] = useState<Shape>('free');
  /** What the boxes say, which may be no number yet. */
  const [typed, setTyped] = useState<Partial<Record<Edge, string>>>({});
  const [refused, setRefused] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  /** The picture that this one was cropped from, once it is asked for. */
  const [before, setBefore] = useState<{ path: string; wider: number } | null>(null);
  const [whole, setWhole] = useState<{ path: string; url: string } | null>(null);
  const image = useRef<HTMLImageElement>(null);
  const first = useRef<HTMLInputElement>(null);
  const drag = useRef<{ edges: readonly Edge[]; x: number; y: number; cut: Cut } | null>(null);

  const path = picture?.path;
  const { wholePicture } = backend;
  useEffect(() => {
    setCut(NOTHING);
    setShape('free');
    setTyped({});
    setRefused(null);
    setBefore(null);
    setWhole(null);
    if (!path || !file) return;
    let live = true;
    void wholePicture?.(file, path).then((found) => live && setBefore(found), () => {});
    return () => {
      live = false;
    };
    // Only another picture starts again.
  }, [path, file, wholePicture]);
  useEffect(() => () => void (whole && URL.revokeObjectURL(whole.url)), [whole]);

  const set = (next: Cut) => {
    setCut(next);
    setTyped({});
  };
  /** The same with sides as long as each other, where the shape asks for that. */
  const fitted = (next: Cut, moved: readonly Edge[], now = shape) => {
    const box = image.current?.getBoundingClientRect();
    return now === 'free' || !box?.width || !box.height ? next : squared(next, moved, box.width, box.height);
  };
  const showWhole = async () => {
    if (!before || !backend.picture) return;
    try {
      // From the document's folder, as the shell found it.
      const at = `/${before.path}`;
      const bytes = await backend.picture(file!, at);
      setWhole({ path: at, url: URL.createObjectURL(new Blob([bytes], { type: kindOf(at) ?? '' })) });
      set(NOTHING);
      setShape('free');
      // The button that was pressed goes.
      first.current?.focus();
    } catch (e) {
      setRefused(String(e));
    }
  };

  const start = (edges: readonly Edge[]) => (e: PointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { edges, x: e.clientX, y: e.clientY, cut };
  };
  const move = (e: PointerEvent<HTMLElement>) => {
    const at = drag.current;
    const box = image.current?.getBoundingClientRect();
    if (!at || !box?.width || !box.height) return;
    const by = { x: ((e.clientX - at.x) / box.width) * 100, y: ((e.clientY - at.y) / box.height) * 100 };
    const next = { ...at.cut };
    if (at.edges.length === 0) {
      // The frame goes along as it is, up to the edges of the picture.
      const x = Math.max(-at.cut.left, Math.min(by.x, at.cut.right));
      const y = Math.max(-at.cut.top, Math.min(by.y, at.cut.bottom));
      next.left += x;
      next.right -= x;
      next.top += y;
      next.bottom -= y;
    }
    for (const [edge, , other] of EDGES) {
      if (!at.edges.includes(edge)) continue;
      const on = edge === 'left' || edge === 'right' ? by.x : by.y;
      const inward = edge === 'left' || edge === 'top' ? on : -on;
      next[edge] = within(at.cut[edge] + inward, 100 - LEAST - at.cut[other]);
    }
    set(at.edges.length === 0 ? next : fitted(next, at.edges));
  };
  const drop = () => {
    drag.current = null;
  };
  const dragged = { onPointerMove: move, onPointerUp: drop, onPointerCancel: drop };

  const type = (edge: Edge, other: Edge, words: string) => {
    setTyped((all) => ({ ...all, [edge]: words }));
    const n = Number(words.trim().replace(',', '.'));
    if (Number.isFinite(n)) setCut((now) => fitted({ ...now, [edge]: within(n, 100 - LEAST - now[other]) }, [edge]));
  };

  const round = shape === 'circle';
  const cuts = round || Object.values(cut).some((n) => n > 0);
  const save = async () => {
    if (!picture || !file || busy || (!cuts && !whole)) return;
    setBusy(true);
    let made: string | null = null;
    try {
      const from = whole?.path ?? picture.path;
      if (cuts) {
        const area = { left: cut.left / 100, top: cut.top / 100, right: 1 - cut.right / 100, bottom: 1 - cut.bottom / 100 };
        made = (await backend.cropPicture?.(file, from, area, round)) ?? null;
      }
      const width = picture.look?.width;
      const share = (whole && before ? before.wider : 1) * (1 - (cut.left + cut.right) / 100);
      const why = await apply({
        op: 'setPicture',
        from: picture.call.start,
        to: picture.call.end,
        path: made ?? from.replace(/^\//, ''),
        ...(width && !picture.look?.beside && share !== 1 ? { width: widthAfter(width, share) } : {}),
      });
      if (why === null) return onClose();
      setRefused(why);
      if (made) await backend.takeBack?.(made);
    } catch (e) {
      setRefused(String(e));
    } finally {
      setBusy(false);
    }
  };

  const shown = whole?.url ?? url;
  const frame = { left: `${cut.left}%`, top: `${cut.top}%`, right: `${cut.right}%`, bottom: `${cut.bottom}%` };
  return (
    <Dialog
      open={picture !== null}
      onOpenChange={(open) => !open && onClose()}
      wide
      title="Crop the picture"
      description="Drag the edges to what you want to keep. The whole picture stays in the document’s folder, so you can go back to it."
      actions={
        <>
          {before && !whole && (
            <Button className="mr-auto" onClick={() => void showWhole()}>
              Show the whole picture
            </Button>
          )}
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void save()} disabled={busy || (!cuts && !whole)}>
            {whole && !cuts ? 'Use the whole picture' : 'Crop'}
          </Button>
        </>
      }
    >
      <DialogBody onKeyDown={onEnter(() => void save())}>
        <div className="flex flex-col gap-4">
          <div className="q-crop">
            <img ref={image} src={shown} alt="" draggable={false} />
            {/* The numbers below say and do the same without a mouse. */}
            <div className={`q-crop-shade${round ? ' q-crop-round' : ''}`} aria-hidden="true">
              <div style={frame} />
            </div>
            <div className="q-crop-frame" aria-hidden="true" style={frame} onPointerDown={start([])} {...dragged}>
              {HANDLES.map((edges) => (
                <span key={edges.join()} data-edges={edges.join(' ')} onPointerDown={start(edges)} {...dragged} />
              ))}
            </div>
          </div>
          <fieldset className="flex flex-wrap items-center gap-x-5 gap-y-2 text-sm">
            <legend className="mb-1.5 font-semibold">Shape</legend>
            {SHAPES.map(([value, label]) => (
              <label key={value} className="flex items-center gap-2">
                <input
                  type="radio"
                  name="q-crop-shape"
                  checked={shape === value}
                  onChange={() => {
                    setShape(value);
                    set(fitted(cut, [], value));
                  }}
                />
                {label}
              </label>
            ))}
          </fieldset>
          <fieldset className="grid grid-cols-2 gap-3 text-sm sm:grid-cols-4">
            <legend className="mb-1.5 font-semibold">Cut off each side, in per cent</legend>
            {EDGES.map(([edge, label, other], n) => (
              <label key={edge} className="flex flex-col gap-1">
                {label}
                <input
                  ref={n === 0 ? first : undefined}
                  type="number"
                  min={0}
                  max={100 - LEAST}
                  step="any"
                  data-autofocus={n === 0 ? true : undefined}
                  value={typed[edge] ?? tenths(cut[edge])}
                  onChange={(e) => type(edge, other, e.target.value)}
                  onFocus={(e) => e.target.select()}
                  onBlur={() => setTyped({})}
                  className="w-full rounded-md border border-divider bg-surface px-2.5 py-2"
                />
              </label>
            ))}
          </fieldset>
          {refused && (
            <p role="alert" className="text-sm text-danger">
              {refused}
            </p>
          )}
        </div>
      </DialogBody>
    </Dialog>
  );
}
