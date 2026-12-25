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
import { inRuns } from './runs.ts';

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

/** The longest wait for the pictures, in milliseconds. After it the pages are printed with what is there. */
const LONGEST_WAIT = 20_000;

/**
 * Calls `then` once every picture in `box` has been read, or could not be.
 * The drawings only point to their pictures (pagePictures.ts), which the web
 * view then reads in its own time: printed sooner, they would be missing.
 * Answers how to stop waiting.
 */
function whenRead(box: Element, then: () => void): () => void {
  const waiting = new Set([...box.querySelectorAll('image')].filter((i) => (i.getAttribute('href') ?? i.getAttribute('xlink:href'))?.startsWith('blob:')));
  let frame = 0;
  const stop = new AbortController();
  // A frame later, so that what has been read is drawn too.
  const go = () => {
    stop.abort();
    frame = requestAnimationFrame(then);
  };
  const longest = setTimeout(go, LONGEST_WAIT);
  stop.signal.addEventListener('abort', () => clearTimeout(longest));
  if (waiting.size === 0) go();
  for (const image of waiting) {
    const read = () => {
      waiting.delete(image);
      if (waiting.size === 0) go();
    };
    image.addEventListener('load', read, { signal: stop.signal });
    image.addEventListener('error', read, { signal: stop.signal });
  }
  return () => {
    stop.abort();
    cancelAnimationFrame(frame);
  };
}

/** Sets the pages out, and calls `onReady` with the size of a sheet once they and their pictures are there. */
export function PrintPages({ pages, onReady }: { pages: readonly Page[]; onReady: (width: number, height: number) => void }) {
  const ready = useRef(onReady);
  ready.current = onReady;
  const sheet = pages[0]!;
  // In whole pixels: a part of one more is a blank sheet after each.
  const height = Math.floor((sheet.height * 96) / 72);
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => whenRead(box.current!, () => ready.current(pages[0]!.width, pages[0]!.height)), [pages]);
  return createPortal(
    <div ref={box} className="print-pages" aria-hidden="true" inert>
      <style>{`@page { size: ${sheet.width}pt ${sheet.height}pt; margin: 0 }`}</style>
      {pages.map((p, i) => (
        <div key={i} className="print-sheet" style={{ width: `${sheet.width}pt`, height }}>
          {/* Typst's SVG of the person's own document: no script, drawn as is. */}
          <div className="print-page" style={placed(p, sheet)} dangerouslySetInnerHTML={{ __html: renamed(inRuns(p.svg)) }} />
        </div>
      ))}
    </div>,
    document.body,
  );
}
