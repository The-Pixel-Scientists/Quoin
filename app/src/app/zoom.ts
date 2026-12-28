// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What Zoom makes larger or smaller: the pages, or where they do not show,
// the writing (issue #461).

import { useEffect, useRef } from 'react';
import { flushSync } from 'react-dom';

const PAGES = '[data-panel="preview"]';
const WRITING = '.quoin-writing';

export type Zoomed = 'pages' | 'writing';

/** What zooms for something done at `on`, or with the keys. */
export function zoomedAt(on?: Element): Zoomed | null {
  if (on) return on.closest(PAGES) ? 'pages' : on.closest(WRITING) ? 'writing' : null;
  return document.querySelector(PAGES) ? 'pages' : 'writing';
}

/** The step from `now` to the next of `sizes`, up or down. The first or last is as far as it goes. */
export function nextSize(sizes: readonly number[], now: number, step: number): number {
  const next = step > 0 ? sizes.find((s) => s > now + 0.001) : sizes.findLast((s) => s < now - 0.001);
  return next ?? now;
}

/** Has what is at the top of the writing stay there while `change` makes its letters another size. */
export function keepingPlace(change: () => void): void {
  const writing = document.querySelector(`${WRITING} .ProseMirror`);
  let pane = writing?.parentElement;
  while (pane && pane.scrollHeight <= pane.clientHeight + 1) pane = pane.parentElement;
  const edge = pane?.getBoundingClientRect().top ?? 0;
  const top = pane && [...writing!.children].find((block) => block.getBoundingClientRect().bottom > edge);
  const was = top?.getBoundingClientRect();
  flushSync(change);
  if (!pane || !top || !was) return;
  const now = top.getBoundingClientRect();
  // As far into it as before, by its share: a long paragraph gets longer.
  const into = was.height > 0 ? Math.max(0, edge - was.top) / was.height : 0;
  pane.scrollTop += now.top + into * now.height - (into > 0 ? edge : was.top);
}

/** How far a wheel turns for one step. A pinch on a touchpad comes as many small turns. */
const TURN = 50;

/** Ctrl and the wheel, or a pinch, over the pages or the writing. */
export function useWheelZoom(zoomBy: (step: number, on: Zoomed) => void) {
  const zoom = useRef(zoomBy);
  zoom.current = zoomBy;
  useEffect(() => {
    let turned = 0;
    let last = 0;
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      // The web view would make the whole window larger, buttons and all.
      e.preventDefault();
      const on = e.target instanceof Element ? zoomedAt(e.target) : null;
      if (!on) return;
      if (e.timeStamp - last > 400 || Math.sign(turned) !== Math.sign(e.deltaY)) turned = 0;
      last = e.timeStamp;
      // Some count in lines, or in pages.
      turned += e.deltaY * (e.deltaMode === 0 ? 1 : TURN);
      if (Math.abs(turned) < TURN) return;
      zoom.current(turned < 0 ? 1 : -1, on);
      turned = 0;
    };
    window.addEventListener('wheel', onWheel, { passive: false });
    return () => window.removeEventListener('wheel', onWheel);
  }, []);
}
