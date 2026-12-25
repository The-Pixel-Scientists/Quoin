// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The pages as Typst draws them, one under another on the desk, at a zoom
// the person sets. Each page is Typst's own SVG at the page's size. When
// the document has an error the last good pages stay, dimmed, so the
// layout never jumps while the person is mid-sentence. A click on a page
// finds the text that drew it, and a mark shows where the editor's caret
// is on the page (issue #13). The pages go to that mark when it moves, unless
// the person has scrolled away from it (issue #213). Only the pages near the
// view are drawn. The others are blank sheets of the same size.

import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode, RefObject } from 'react';

import { cx } from '../fairfold/cx.ts';
import type { Page } from '../app/store.tsx';
import type { PagePoint } from '../app/backend.ts';
import { inRuns } from './runs.ts';

/** Points to CSS pixels. */
const PX_PER_PT = 96 / 72;

export const ZOOMS = [0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 2] as const;

/**
 * Whether `sheet` is in its pane, or no more than the pane's height outside it.
 * A page is thousands of letters, each an element of its own, and the browser
 * goes through them all whenever something over the page changes: a window took
 * seconds to open beside a long document.
 */
function useNear(sheet: RefObject<HTMLElement | null>): boolean {
  const [near, setNear] = useState(typeof IntersectionObserver === 'undefined');
  useEffect(() => {
    if (!sheet.current || typeof IntersectionObserver === 'undefined') return;
    const watch = new IntersectionObserver((seen) => setNear(seen.at(-1)!.isIntersecting), { root: sheet.current.closest('[data-pages]'), rootMargin: '100% 0px' });
    watch.observe(sheet.current);
    return () => watch.disconnect();
  }, [sheet]);
  return near;
}

const DrawnPage = memo(function DrawnPage({ page, index, zoom, onPoint }: { page: Page; index: number; zoom: number; onPoint?: ((point: PagePoint) => void) | undefined }) {
  const sheet = useRef<HTMLDivElement>(null);
  const near = useNear(sheet);
  // Its links go nowhere from here, so the keyboard does not stop at them.
  const drawing = useMemo(() => (near ? inRuns(page.svg).replace(/<a(?=\s)/g, '<a tabindex="-1"') : ''), [near, page.svg]);
  return (
    <div
      ref={sheet}
      data-page={index}
      className="quoin-page"
      style={{ width: page.width * PX_PER_PT * zoom, height: page.height * PX_PER_PT * zoom }}
      onAuxClick={(e) => e.preventDefault()}
      onClick={(e) => {
        // Typst draws links as real ones: following it would replace the
        // whole window, with whatever is not saved.
        e.preventDefault();
        if (!onPoint) return;
        const box = e.currentTarget.getBoundingClientRect();
        const scale = PX_PER_PT * zoom;
        onPoint({ page: index, x: (e.clientX - box.left) / scale, y: (e.clientY - box.top) / scale });
      }}
      // Typst's SVG of the person's own document: no script, drawn as is.
      // Its letters are shapes, so a screen reader has nothing to read.
      aria-hidden="true"
      dangerouslySetInnerHTML={{ __html: drawing }}
    />
  );
});

/** Where the editor's caret is on the page: a short bar in the margin colour, decoration only. */
function Caret({ at, zoom, main }: { at: PagePoint; zoom: number; main: boolean }) {
  const scale = PX_PER_PT * zoom;
  return <span aria-hidden="true" data-caret={main ? 'main' : ''} className="pointer-events-none absolute w-0.5 rounded-full bg-quoin-red" style={{ left: at.x * scale - 2, top: (at.y - 9) * scale, height: 11 * scale }} />;
}

/** How far the caret goes, in points, before the pages follow it from out of view. */
const FAR = 40;

/** Whether the caret drawn in `pane` can be seen, and where it is from the pane's top. */
function caretIn(pane: HTMLElement): { seen: boolean; top: number } | null {
  const mark = pane.querySelector('[data-caret="main"]')?.getBoundingClientRect();
  if (!mark) return null;
  const box = pane.getBoundingClientRect();
  return { seen: mark.top >= box.top && mark.bottom <= box.bottom, top: mark.top - box.top };
}

/** Null zoom means fit the widest page to the pane. */
export type Zoom = number | null;

/** The zoom that fits pages of `widthPt` into `available` CSS pixels, within the zoom steps. */
export function fitZoom(widthPt: number, available: number): number {
  if (widthPt <= 0 || available <= 0) return 1;
  const fit = available / (widthPt * PX_PER_PT);
  return Math.min(ZOOMS[ZOOMS.length - 1]!, Math.max(ZOOMS[0]!, fit));
}

export function PagePreview({ pages, zoom, stale, onFit, onPoint, carets = [], bar, layer }: { pages: Page[]; zoom: Zoom; stale: boolean; onFit?: (zoom: number) => void; onPoint?: (point: PagePoint) => void; carets?: PagePoint[]; /** Controls above the pages. */ bar?: ReactNode; /** Something drawn over a page, at `scale` CSS pixels to a point. */ layer?: (page: number, scale: number) => ReactNode }) {
  const pane = useRef<HTMLOListElement>(null);
  const [fit, setFit] = useState(1);
  const widest = pages.reduce((w, p) => Math.max(w, p.width), 0);
  useLayoutEffect(() => {
    const el = pane.current;
    if (!el) return;
    // The pane's padding, 2rem each side, is left as desk around the page.
    const measure = () => setFit(fitZoom(widest, el.clientWidth - 64));
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(el);
    return () => watch.disconnect();
  }, [widest]);
  const shown = zoom ?? fit;
  useLayoutEffect(() => onFit?.(fit), [fit, onFit]);
  // The first place is the one in the writing; others repeat it, as a list of
  // contents does.
  const caret = carets[0];
  const was = useRef<PagePoint | undefined>(undefined);
  /** The person scrolled the caret out of view, to look at something else. */
  const away = useRef(false);
  useLayoutEffect(() => {
    const el = pane.current;
    const at = el && caret && caretIn(el);
    if (!at) return;
    const from = was.current;
    was.current = caret;
    const far = !from || from.page !== caret.page || Math.abs(from.y - caret.y) > FAR;
    if (at.seen || (away.current && !far)) return;
    away.current = false;
    el.scrollTop += at.top - el.clientHeight / 3;
  }, [caret, pages, shown]);
  return (
    <section aria-label="Pages" className="flex min-h-0 min-w-0 flex-1 flex-col bg-desk">
      {bar}
      <ol ref={pane} data-pages aria-label={pages.length === 1 ? '1 page' : `${pages.length} pages`} tabIndex={0} onScroll={(e) => (away.current = caretIn(e.currentTarget)?.seen === false)} className={cx('-outline-offset-2 flex min-h-0 flex-1 flex-col items-center gap-6 overflow-auto p-8 transition-opacity duration-(--motion-fast)', stale && 'opacity-60')}>
        {pages.map((p, i) => (
          // Keyed by place, so what is over a page keeps its focus when the page is drawn again.
          <li key={i} aria-label={`Page ${i + 1}`} className="relative shrink-0">
            <DrawnPage page={p} index={i} zoom={shown} onPoint={onPoint} />
            {carets
              .filter((c) => c.page === i)
              .map((c, j) => (
                <Caret key={j} at={c} zoom={shown} main={c === caret} />
              ))}
            {layer?.(i, PX_PER_PT * shown)}
          </li>
        ))}
      </ol>
    </section>
  );
}
