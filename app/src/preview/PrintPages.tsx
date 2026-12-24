// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The pages set out for the printer (issue #208): Typst's own drawing of
// each, one to a sheet, with nothing of the window around them. quoin.css
// shows these in print and the window on screen. A web view prints every
// sheet at one size, the first page's: a page that lies the other way is
// turned, and a larger one is drawn smaller.

import { useLayoutEffect, useRef } from 'react';
import type { CSSProperties } from 'react';
import { createPortal } from 'react-dom';

import type { Page } from '../app/store.tsx';

type Size = Pick<Page, 'width' | 'height'>;

/** How a page lies on a sheet: in the middle, turned and drawn smaller where it has to be. */
export function placed(page: Size, sheet: Size): CSSProperties {
  const turned = page.width > page.height !== sheet.width > sheet.height && page.width !== page.height;
  const [across, down] = turned ? [page.height, page.width] : [page.width, page.height];
  const scale = Math.min(1, sheet.width / across, sheet.height / down);
  // Placed from the corner: a web view cuts a drawing where a sheet would end before it turns it.
  const [left, top] = [(sheet.width - across * scale) / 2, (sheet.height - down * scale) / 2];
  const transform = [`translate(${left + (turned ? across * scale : 0)}pt, ${top}pt)`, ...(turned ? ['rotate(90deg)'] : []), ...(scale < 1 ? [`scale(${scale})`] : [])].join(' ');
  return { width: `${page.width}pt`, height: `${page.height}pt`, transform };
}

/**
 * A drawing with names of its own for its shades and clips. The preview has
 * the same drawing, and a name goes to the first of that name in the window:
 * the preview's, which is not there in print.
 */
export const renamed = (svg: string) => svg.replace(/\sid="|href="#|url\(#/g, '$&print-');

/** Sets the pages out, and calls `onReady` with the size of a sheet once they are there. */
export function PrintPages({ pages, onReady }: { pages: readonly Page[]; onReady: (width: number, height: number) => void }) {
  const ready = useRef(onReady);
  ready.current = onReady;
  const sheet = pages[0]!;
  // In whole pixels: a part of one more is a blank sheet after each.
  const height = Math.floor((sheet.height * 96) / 72);
  useLayoutEffect(() => {
    const frame = requestAnimationFrame(() => ready.current(pages[0]!.width, pages[0]!.height));
    return () => cancelAnimationFrame(frame);
  }, [pages]);
  return createPortal(
    <div className="print-pages" aria-hidden="true" inert>
      <style>{`@page { size: ${sheet.width}pt ${sheet.height}pt; margin: 0 }`}</style>
      {pages.map((p, i) => (
        <div key={i} className="print-sheet" style={{ width: `${sheet.width}pt`, height }}>
          {/* Typst's SVG of the person's own document: no script, drawn as is. */}
          <div className="print-page" style={placed(p, sheet)} dangerouslySetInnerHTML={{ __html: renamed(p.svg) }} />
        </div>
      ))}
    </div>,
    document.body,
  );
}
