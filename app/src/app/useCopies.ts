// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A copy of the document for each row of a data file, such as a letter for
// each person: what the copies are for, and which one the pages show.

import { useCallback, useEffect, useState } from 'react';

import type { Backend, Copies } from './backend.ts';

export interface ShownCopy {
  copies: Copies;
  /** The row on the pages, from 1. */
  row: number;
  show: (row: number) => void;
}

/** The copies the open document has, or null for one that is only itself. */
export function useCopies({ backend, root, text, diskChanges, redraw, failed }: {
  backend: Backend;
  root: string | null;
  /** The file being edited: the calls in it may come and go. */
  text: string;
  diskChanges: number;
  /** Draws the pages again. */
  redraw: () => Promise<void>;
  failed: (why: unknown) => void;
}): ShownCopy | null {
  const [copies, setCopies] = useState<Copies | null>(null);
  const [row, setRow] = useState(1);
  const calls = (text.match(/data-each\([^,)]*/g) ?? []).join();
  useEffect(() => setRow(1), [root]);
  useEffect(() => {
    if (!backend.copies || root === null) return setCopies(null);
    let live = true;
    backend.copies.find().then(
      (found) => live && setCopies(found),
      () => live && setCopies(null),
    );
    return () => {
      live = false;
    };
  }, [backend, root, calls, diskChanges]);
  const show = useCallback(
    (row: number) => {
      setRow(row);
      backend.copies!.show(row).then(redraw).catch(failed);
    },
    [backend, redraw, failed],
  );
  // The file may have fewer rows than it had.
  const count = copies?.count ?? 0;
  useEffect(() => {
    if (count > 0 && row > count) show(count);
  }, [count, row, show]);
  return copies && count > 1 ? { copies, row, show } : null;
}
