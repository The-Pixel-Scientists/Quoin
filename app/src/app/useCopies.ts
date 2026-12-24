// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A copy of the document for each row of a data file, such as a letter for
// each person: what the copies are for, and which one the pages show.

import { useCallback, useEffect, useRef, useState } from 'react';

import type { Backend, Copies } from './backend.ts';

export interface ShownCopy {
  copies: Copies;
  /** The row on the pages, from 1. */
  row: number;
  show: (row: number) => void;
}

/** The copies the open document has, or null for one that is only itself. */
export function useCopies({ backend, doc, text, diskChanges, drawn, redraw, failed }: {
  backend: Backend;
  /** The open document: another object once one is opened, the same one too. */
  doc: object | null;
  /** The file being edited: the calls in it may come and go. */
  text: string;
  diskChanges: number;
  /** Waits for the pages as the writing is now. */
  drawn: () => Promise<unknown>;
  /** Draws the pages again. */
  redraw: () => Promise<void>;
  failed: (why: unknown) => void;
}): ShownCopy | null {
  const [copies, setCopies] = useState<Copies | null>(null);
  const [row, setRow] = useState(1);
  /** How many times a row was asked for. */
  const asked = useRef(0);
  // To the bracket that ends each, and not one in a file's name.
  const calls = (text.match(/data-each\((?:"(?:[^"\\]|\\.)*"|[^")])*\)?/g) ?? []).join();
  useEffect(() => {
    const { copies } = backend;
    if (!copies || doc === null) return setCopies(null);
    let live = true;
    const before = asked.current;
    const look = async () => {
      // The shell has the writing by then.
      await drawn();
      const found = live ? await copies.find() : null;
      if (!live) return;
      setCopies(found);
      // It knows which copy it draws: the first, for a document just opened.
      if (found && asked.current === before) setRow(found.shown);
    };
    look().catch(() => live && setCopies(null));
    return () => {
      live = false;
    };
  }, [backend, doc, calls, diskChanges, drawn]);
  const show = useCallback(
    (row: number) => {
      asked.current++;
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
