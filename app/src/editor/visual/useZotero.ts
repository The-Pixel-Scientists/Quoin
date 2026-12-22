// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Keeps the entries a document took from Zotero as Zotero has them now:
// read again when the document opens, and when the person comes back to
// Quoin from another window, which is when they may have changed one. The
// shell writes the file only if an entry changed, and its folder watcher
// then redraws the pages and the citations.

import { useEffect } from 'react';

import type { Backend } from '../../app/backend.ts';

/** The least time between two readings, in milliseconds. */
const REST = 5000;

export function useZotero(backend: Backend, root: string | null | undefined): void {
  const zotero = backend.zotero;
  useEffect(() => {
    if (!zotero || !root) return;
    let last = -Infinity;
    const read = () => {
      if (performance.now() - last < REST) return;
      last = performance.now();
      // Nothing to say when it fails: the document has its own copy.
      zotero.refresh().catch(() => {});
    };
    read();
    window.addEventListener('focus', read);
    return () => window.removeEventListener('focus', read);
  }, [zotero, root]);
}
