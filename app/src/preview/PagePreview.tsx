// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The pages as Typst draws them, one under another on the desk, at a zoom
// the person sets. Each page is Typst's own SVG at the page's size. When
// the document has an error the last good pages stay, dimmed, so the
// layout never jumps while the person is mid-sentence.

import { memo, useLayoutEffect, useRef, useState } from 'react';

import { cx } from '../fairfold/cx.ts';
import type { Page } from '../app/store.tsx';

/** Points to CSS pixels. */
const PX_PER_PT = 96 / 72;

export const ZOOMS = [0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 2] as const;

const DrawnPage = memo(function DrawnPage({ page, index, zoom }: { page: Page; index: number; zoom: number }) {
  return (
    <li
      aria-label={`Page ${index + 1}`}
      className="quoin-page shrink-0"
      style={{ width: page.width * PX_PER_PT * zoom, height: page.height * PX_PER_PT * zoom }}
      // Typst's SVG of the person's own document: no script, drawn as is.
      dangerouslySetInnerHTML={{ __html: page.svg }}
    />
  );
});

/** Null zoom means fit the widest page to the pane. */
export type Zoom = number | null;

/** The zoom that fits pages of `widthPt` into `available` CSS pixels, within the zoom steps. */
export function fitZoom(widthPt: number, available: number): number {
  if (widthPt <= 0 || available <= 0) return 1;
  const fit = available / (widthPt * PX_PER_PT);
  return Math.min(ZOOMS[ZOOMS.length - 1]!, Math.max(ZOOMS[0]!, fit));
}

export function PagePreview({ pages, zoom, stale, onFit }: { pages: Page[]; zoom: Zoom; stale: boolean; onFit?: (zoom: number) => void }) {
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
  return (
    <section aria-label="Pages" className="flex min-h-0 min-w-0 flex-1 flex-col bg-desk">
      <ol ref={pane} className={cx('flex min-h-0 flex-1 flex-col items-center gap-6 overflow-auto p-8 transition-opacity duration-(--motion-fast)', stale && 'opacity-60')}>
        {pages.map((p, i) => (
          <DrawnPage key={`${i}-${p.hash}`} page={p} index={i} zoom={shown} />
        ))}
      </ol>
    </section>
  );
}
