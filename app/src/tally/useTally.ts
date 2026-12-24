// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Asks whether Tally has newer figures than the document: when it opens,
// and when the person comes back to Quoin from another window, which is
// when they may have saved a project. Nothing in the document changes for
// it. Each time a project is saved again the person hears of it once, and
// the status line says so until they have looked.

import { useCallback, useEffect, useRef, useState } from 'react';

import type { Backend } from '../app/backend.ts';
import { hasNewer } from './tally.ts';
import type { TallyNews } from './tally.ts';

/** The least time between two readings, in milliseconds. */
const REST = 5000;

const NONE: TallyNews[] = [];

export function useTally(backend: Backend, root: string | null | undefined, onNewer: () => void): { news: TallyNews[]; check: () => Promise<TallyNews[]> } {
  const tally = backend.tally;
  const [news, setNews] = useState(NONE);
  const said = useRef('');
  const tell = useRef(onNewer);
  useEffect(() => {
    tell.current = onNewer;
  });
  const check = useCallback(async () => {
    if (!tally || !root) return NONE;
    const found = await tally.news();
    setNews(found);
    return found;
  }, [tally, root]);
  useEffect(() => {
    if (!tally || !root) return;
    let last = -Infinity;
    let live = true;
    const read = () => {
      if (performance.now() - last < REST) return;
      last = performance.now();
      check().then(
        (found) => {
          const stamps = found.map((n) => n.stamp).join();
          if (!live || !hasNewer(found) || said.current === stamps) return;
          said.current = stamps;
          tell.current();
        },
        // The document has its own copy, so there is nothing to say.
        () => {},
      );
    };
    read();
    window.addEventListener('focus', read);
    return () => {
      live = false;
      window.removeEventListener('focus', read);
    };
  }, [tally, root, check]);
  return { news, check };
}
