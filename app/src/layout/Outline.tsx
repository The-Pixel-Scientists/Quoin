// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The headings of the document: under the file being written in, in the side
// column, and of every file in the outline panel. Choosing one goes there.
// One of the file on screen can be moved, with all that is under it, by
// dragging it, with Alt and an arrow key, or with the two buttons it shows
// (issue #351).

import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import type { KeyboardEvent, PointerEvent } from 'react';

import type { Heading, SectionPlace } from '../editor/visual/model.ts';
import { cx } from '../fairfold/cx.ts';
import { Icon } from '../ui/icons.tsx';

/** A heading as it is listed. */
export interface Listed extends Heading {
  file: string;
  /** What the pages print before it, such as "2.1". */
  number: string;
}

const encoder = new TextEncoder();

/** The headings of Typst source (`= Title`, `== Section`), outside raw blocks. */
export function headings(text: string): Heading[] {
  const out: Heading[] = [];
  let offset = 0;
  let raw = false;
  for (const line of text.split('\n')) {
    if (/^\s*```/.test(line)) raw = !raw;
    const m = raw ? null : /^\s*(=+)\s+(.+?)\s*(<[\w:.-]+>)?\s*$/.exec(line);
    if (m) out.push({ level: m[1]!.length, text: m[2]!, start: offset, block: -1, nth: out.length });
    offset += encoder.encode(line).length + 1;
  }
  return out;
}

/** Under the file being written in, where its headings go. The side column makes it, and the writing fills it. */
let place: HTMLElement | null = null;
const waiting = new Set<() => void>();
export const setHeadingsPlace = (el: HTMLElement | null) => {
  place = el;
  waiting.forEach((f) => f());
};
export const useHeadingsPlace = () =>
  useSyncExternalStore(
    (f) => {
      waiting.add(f);
      return () => waiting.delete(f);
    },
    () => place,
  );

/** The heading the words in `block` are under. */
export function headingAt(list: readonly Listed[], file: string | null, block: number | null): number {
  if (block === null) return -1;
  return list.findLastIndex((h) => h.file === file && h.block <= block);
}

/** The row to draw a line over while a heading is dragged to `y`, or how many there are for the end. */
function gapAt(rows: HTMLElement[], y: number): number {
  const under = rows.findIndex((r) => {
    const b = r.getBoundingClientRect();
    return y < b.top + b.height / 2;
  });
  return under < 0 ? rows.length : under;
}

interface Props {
  list: readonly Listed[];
  /** The file on screen, whose headings can be moved. */
  file: string | null;
  /** The heading the cursor is under, by its place in the list, or -1. */
  current: number;
  onChoose: (heading: Listed) => void;
  /** Moves a heading with all that is under it, and says whether it did. Missing where that cannot be done. */
  onMove?: ((heading: Listed, to: SectionPlace) => Promise<boolean>) | undefined;
}

/** The keys that move a section with Alt, or change its level where it is. */
const WAYS = [
  { key: 'ArrowUp', place: 'up' },
  { key: 'ArrowDown', place: 'down' },
  { key: 'ArrowRight', place: 'in' },
  { key: 'ArrowLeft', place: 'out' },
] as const;

/** How far the pointer goes before it drags, in pixels. */
const FAR = 5;

/** How near the edge of a long list a heading is dragged for the list to scroll, in pixels, and how far it goes at a time. */
const EDGE = 24;
const STEP = 6;

/** What `el` scrolls in. */
function scrollerOf(el: HTMLElement | null): HTMLElement | null {
  let up = el?.parentElement ?? null;
  while (up && up.scrollHeight <= up.clientHeight) up = up.parentElement;
  return up;
}

/** The headings. The same props draw nothing again, so typing does not wait for a long list. */
export const Headings = memo(function Headings({ list, file, current, onChoose, onMove }: Props) {
  const box = useRef<HTMLUListElement>(null);
  /** The one row that Tab stops at. */
  const [stop, setStop] = useState<number | null>(null);
  const at = Math.min(stop ?? Math.max(current, 0), list.length - 1);
  const [drag, setDrag] = useState<{ from: number; to: number } | null>(null);
  const pressed = useRef<{ n: number; y: number } | null>(null);
  const dragged = useRef(false);
  /** Where the pointer is while it drags. */
  const pointer = useRef(0);
  /** A heading was moved with the keyboard, which goes along with it. */
  const follow = useRef(false);
  const least = useMemo(() => Math.min(...list.map((h) => h.level)), [list]);

  const rows = () => [...(box.current?.querySelectorAll<HTMLElement>('[data-heading]') ?? [])];
  useLayoutEffect(() => {
    if (current >= 0) rows()[current]?.scrollIntoView?.({ block: 'nearest' });
    if (!follow.current || current < 0) return;
    follow.current = false;
    setStop(current);
    rows()[current]?.focus({ preventScroll: true });
  }, [current, list]);

  const movable = (h: Listed) => onMove !== undefined && h.file === file && h.block >= 0;
  const move = (h: Listed, to: SectionPlace) => {
    follow.current = box.current?.contains(document.activeElement) ?? false;
    // One that stays where it is has nothing to go along with.
    void onMove?.(h, to).then((moved) => moved || (follow.current = false));
  };

  const over = (from: number) => {
    const to = gapAt(rows(), pointer.current);
    setDrag((d) => (d?.from === from && d.to === to ? d : { from, to }));
  };

  // A long list scrolls while a heading is held at its edge, and Escape lets go.
  const held = drag?.from ?? null;
  useEffect(() => {
    if (held === null) return;
    const timer = setInterval(() => {
      const list = scrollerOf(box.current);
      if (!list) return;
      const { top, bottom } = list.getBoundingClientRect();
      const by = pointer.current < top + EDGE ? -STEP : pointer.current > bottom - EDGE ? STEP : 0;
      if (by === 0) return;
      list.scrollTop += by;
      over(held);
    }, 16);
    const stopIt = (e: globalThis.KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      pressed.current = null;
      setDrag(null);
    };
    window.addEventListener('keydown', stopIt, true);
    return () => {
      clearInterval(timer);
      window.removeEventListener('keydown', stopIt, true);
    };
  }, [held]);

  const onKeyDown = (e: KeyboardEvent, n: number) => {
    const h = list[n]!;
    const step = { ArrowUp: -1, ArrowDown: 1 }[e.key];
    const place = WAYS.find((w) => w.key === e.key)?.place;
    if (e.altKey && place) {
      e.preventDefault();
      if (movable(h)) move(h, place);
      return;
    }
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const to = step ? n + step : { Home: 0, End: list.length - 1 }[e.key];
    if (to === undefined || !list[to]) return;
    e.preventDefault();
    setStop(to);
    rows()[to]?.focus();
  };

  const onPointerMove = (e: PointerEvent<HTMLElement>) => {
    const p = pressed.current;
    if (!p || (!drag && Math.abs(e.clientY - p.y) < FAR)) return;
    if (!drag) e.currentTarget.setPointerCapture?.(e.pointerId);
    dragged.current = true;
    pointer.current = e.clientY;
    over(p.n);
  };
  /** Whether a heading let go over row `to` would go anywhere: not into itself, and not out of its file. */
  const lands = (from: number, to: number) => {
    const h = list[from]!;
    const after = list.findIndex((x, i) => i > from && x.file === h.file && x.level <= h.level);
    if (to >= from && to <= (after < 0 ? list.length : after)) return false;
    if (list[to]?.file === h.file) return true;
    // Before a chapter in a file of its own is still in the section above it, unless nothing of this file comes later.
    return list[to - 1]?.file === h.file && !list.slice(to).some((x) => x.file === h.file);
  };
  const onPointerUp = () => {
    pressed.current = null;
    if (!drag) return;
    setDrag(null);
    const { from, to } = drag;
    if (!lands(from, to)) return;
    const over = list[to];
    move(list[from]!, over?.file === list[from]!.file ? { before: over.block } : 'end');
  };

  const line = drag && lands(drag.from, drag.to) ? drag.to : null;
  return (
    <ul ref={box} aria-label="Headings" className={cx('flex min-h-0 flex-col', drag && 'cursor-grabbing')}>
      {list.map((h, n) => (
        <li
          key={`${h.file}:${n}`}
          className={cx(
            'group relative flex items-center rounded-md hover:bg-sunken',
            n === current && 'bg-sunken',
            drag?.from === n && 'opacity-50',
            line === n && 'before:absolute before:inset-x-1 before:-top-px before:h-0.5 before:bg-accent',
            line === list.length && n === list.length - 1 && 'after:absolute after:inset-x-1 after:-bottom-px after:h-0.5 after:bg-accent',
          )}
        >
          <button
            type="button"
            data-heading
            // One that is cut short is shown whole.
            onPointerEnter={(e) => {
              const words = e.currentTarget.lastElementChild!;
              e.currentTarget.title = words.scrollWidth > words.clientWidth ? h.text : '';
            }}
            aria-current={n === current ? 'location' : undefined}
            aria-keyshortcuts={movable(h) ? WAYS.map((w) => `Alt+${w.key}`).join(' ') : undefined}
            tabIndex={n === at ? 0 : -1}
            onFocus={() => setStop(n)}
            onBlur={() => setStop(null)}
            onKeyDown={(e) => onKeyDown(e, n)}
            onPointerDown={(e) => {
              dragged.current = false;
              pressed.current = e.button === 0 && movable(h) ? { n, y: e.clientY } : null;
            }}
            onPointerMove={onPointerMove}
            onPointerUp={onPointerUp}
            onPointerCancel={() => {
              pressed.current = null;
              setDrag(null);
            }}
            onClick={() => {
              // The click that ends a drag is none.
              if (!dragged.current) onChoose(h);
              dragged.current = false;
            }}
            style={{ paddingLeft: `${0.625 + (h.level - least) * 0.75}rem` }}
            className={cx('flex min-h-target min-w-0 flex-1 items-baseline gap-1.5 rounded-md py-1 pr-2 text-left text-sm', n === current ? 'font-semibold text-ink' : 'text-muted group-hover:text-ink')}
          >
            {h.number && <span className="shrink-0 tabular-nums">{h.number}</span>}
            <span className="truncate">{h.text}</span>
          </button>
          {movable(h) && !drag && (
            <span className="absolute right-0 hidden rounded-md bg-sunken group-focus-within:flex group-hover:flex">
              {(['up', 'down'] as const).map((way) => (
                <button
                  key={way}
                  type="button"
                  tabIndex={-1}
                  title={`Move this section ${way} (Alt+${way === 'up' ? '↑' : '↓'})`}
                  aria-label={`Move ${h.text} ${way}`}
                  onClick={() => move(h, way)}
                  className="inline-flex min-h-target min-w-target items-center justify-center rounded-md text-muted hover:text-ink"
                >
                  <Icon name="chevron" className={way === 'up' ? '-rotate-90' : 'rotate-90'} />
                </button>
              ))}
            </span>
          )}
        </li>
      ))}
    </ul>
  );
});

/** The panel, with the headings of the whole document. */
export function Outline(props: Props) {
  return (
    <section aria-labelledby="outline-heading" className="flex min-h-0 flex-col">
      <h2 id="outline-heading" className="px-4 pt-3 pb-1.5 text-xs font-semibold tracking-wide text-muted uppercase">
        Outline
      </h2>
      {props.list.length === 0 ? (
        <p className="px-4 text-sm text-muted">No headings yet. Those you write are listed here.</p>
      ) : (
        <div className="min-h-0 overflow-y-auto px-2 pb-3">
          <Headings {...props} />
        </div>
      )}
    </section>
  );
}
