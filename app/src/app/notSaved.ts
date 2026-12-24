// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A save that did not happen, and what the person wants done about it. The
// writing stays in the window until there is somewhere for it to go.

import { useCallback, useRef, useState } from 'react';

/** Someone else changed the file, the document's folder has gone, or the disk would not take it. */
export type Trouble = 'changed' | 'gone' | 'disk';

export class NotSaved extends Error {
  /** The file, once it is known which of them it was. */
  file = '';
  constructor(
    message: string,
    readonly trouble: Trouble,
  ) {
    super(message);
  }
}

export type Answer =
  | { do: 'cancel' }
  /** Try the same thing again. */
  | { do: 'again' }
  /** Write over the other version. */
  | { do: 'replace' }
  /** Put the other version beside this one first. */
  | { do: 'both' }
  /** Make a copy of the document there, and go on in it. */
  | { do: 'elsewhere'; path: string }
  /** The document's folder is there now. */
  | { do: 'found'; path: string };

export interface Stopped {
  file: string;
  trouble: Trouble;
  /** What went wrong, as a clause with no full stop. */
  why: string;
}

/** Asks one question at a time. */
export function useStopped() {
  const [stopped, setStopped] = useState<Stopped | null>(null);
  const waiting = useRef<((answer: Answer) => void) | null>(null);
  const ask = useCallback((e: NotSaved): Promise<Answer> => {
    // Already being asked about: a second save has nothing to add.
    if (waiting.current) return Promise.resolve({ do: 'cancel' });
    setStopped({ file: e.file, trouble: e.trouble, why: e.message });
    return new Promise((r) => (waiting.current = r));
  }, []);
  const answerStopped = useCallback((answer: Answer) => {
    setStopped(null);
    waiting.current?.(answer);
    waiting.current = null;
  }, []);
  return { stopped, ask, answerStopped };
}

const OTHER = /^(.*) (\(other version(?: \d+)?\))(\.[^./]+)?$/;

/** The file that `file` is another version of, and what its name says of that, such as "(other version 2)". */
export function otherOf(file: string): { of: string; which: string } | null {
  const m = OTHER.exec(file);
  return m && { of: m[1]! + (m[3] ?? ''), which: m[2]! };
}

/** A name for the other version of `file`, beside it, that nothing in `files` has. */
export function besideName(file: string, files: readonly string[]): string {
  const dot = file.lastIndexOf('.');
  const at = dot > file.lastIndexOf('/') + 1 ? dot : file.length;
  const taken = new Set(files.map((f) => f.toLowerCase()));
  for (let n = 1; ; n++) {
    const name = `${file.slice(0, at)} (other version${n === 1 ? '' : ` ${n}`})${file.slice(at)}`;
    if (!taken.has(name.toLowerCase())) return name;
  }
}
