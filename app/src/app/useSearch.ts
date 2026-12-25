// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Finding and replacing words in every file of the document (issue #204).
// The shell finds them; each file is then changed as Replace all changes one,
// so it stays unsaved and has a step of its own to undo.

import { useMemo } from 'react';
import type { RefObject } from 'react';

import type { EditIn } from '../assistant/edits.ts';
import type { Backend, FoundIn } from './backend.ts';
import type { Toast } from './store.tsx';

export interface Search {
  find: (query: string, matchCase: boolean) => Promise<FoundIn[]>;
  /** Replaces every match in every file, and says so with a button that takes it all back. */
  replaceAll: (query: string, text: string, matchCase: boolean) => Promise<void>;
}

const some = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

interface Needs {
  backend: Backend;
  /** Edits and compiles, one after another. */
  queue: RefObject<Promise<unknown>>;
  textOf: (file: string) => Promise<string>;
  make: EditIn;
  /** What the person knows a file as. */
  nameOf: (file: string) => string;
  say: (text: string, tone?: Toast['tone'], urgent?: boolean, action?: Toast['action']) => void;
}

export function useSearch({ backend, queue, textOf, make, say, nameOf }: Needs): Search | null {
  return useMemo(() => {
    if (!backend.findInFiles) return null;
    const look = backend.findInFiles;
    const find = async (query: string, matchCase: boolean) => {
      // The shell has what was typed last once the edits before this are done.
      await queue.current;
      return look(query, matchCase);
    };
    const tried = (file: string, edit: Parameters<EditIn>[1]) => make(file, edit).catch(() => false);

    const undo = async (done: { file: string; before: string; after: string }[]) => {
      const kept: string[] = [];
      for (const { file, before, after } of done) {
        const undone = (await textOf(file)) === after && (await tried(file, { op: 'undo' }));
        if (undone && (await textOf(file)) === before) continue;
        // The last step was not the replacement, though the words are the same: put it back.
        if (undone) await tried(file, { op: 'redo' });
        kept.push(file);
      }
      if (kept.length === 0) say('The replacements are undone.', 'success');
      else say(`${kept.map(nameOf).join(', ')} changed since, so the replacements there were kept. Undo in the editor steps back through every change.`, 'neutral', true);
    };

    const replaceAll = async (query: string, text: string, matchCase: boolean) => {
      const done: { file: string; before: string; after: string }[] = [];
      const missed: string[] = [];
      let count = 0;
      for (const found of await find(query, matchCase)) {
        const before = await textOf(found.file);
        if (await tried(found.file, { op: 'replaceAll', query, text, matchCase })) {
          done.push({ file: found.file, before, after: await textOf(found.file) });
          count += found.count;
        } else missed.push(found.file);
      }
      const undoing = { label: 'Undo', run: () => void undo(done) };
      if (done.length > 0) say(`Replaced ${some(count, 'match', 'matches')} in ${some(done.length, 'file', 'files')}.`, 'success', false, undoing);
      if (missed.length > 0) say(`Nothing was replaced in ${missed.map(nameOf).join(', ')}. Open it and try again there.`, 'danger');
    };
    return { find, replaceAll };
  }, [backend, queue, textOf, make, say, nameOf]);
}
