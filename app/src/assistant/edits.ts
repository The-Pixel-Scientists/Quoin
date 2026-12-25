// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Changes asked for by an assistant the person has connected (issue #50).
// The shell holds what the change is and only tells this window that there
// is one; the window has the shell make it, between the person's own edits,
// and keeps it like any other unsaved change. If the person typed on in the
// meantime their text wins and the assistant is told to read again.

import { useCallback, useEffect } from 'react';
import type { RefObject } from 'react';

import type { Backend } from '../app/backend.ts';
import type { Toast } from '../app/store.tsx';
import type { Edit } from '../editor/visual/model.ts';

/** The visual editor on screen: its file, and its queue of edits. */
interface VisualTarget {
  file: string;
  /** Whether it is drawn now: with only the pages shown it is not. */
  ready: () => boolean;
  /** Whether the person is part way through something there that remembers a place in the text: a dialog, or a word an input method is composing. */
  busy: () => boolean;
  /** Answers why the edit was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
}

let visual: VisualTarget | null = null;

/** The visual editor registers here while it shows a file. */
export function setVisualTarget(target: VisualTarget | null) {
  visual = target;
}

/** How many bytes on each side of a cursor say which words it was in. */
const AROUND = 24;
/** How many bytes further than the text grew or shrank a cursor's words can have moved and still be close by. */
const NEARBY = 256;

/**
 * Where a cursor at source bytes `keep` belongs after a change somewhere
 * else took `before` to `after`: on the same words. What was put in just
 * where the cursor is comes after it, or with `past`, before it, and outside
 * the words that are selected.
 */
export function movedWith(before: string, after: string, keep: { from: number; to: number }, past = false): { from: number; to: number } {
  const encoder = new TextEncoder();
  const a = encoder.encode(before);
  const b = encoder.encode(after);
  const most = Math.min(a.length, b.length);
  let head = 0;
  while (head < most && a[head] === b[head]) head++;
  let tail = 0;
  while (tail < most - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  // A character for each byte, for finding what was around the cursor where
  // more than one place changed.
  const bytes = new TextDecoder('latin1');
  const grown = Math.abs(b.length - a.length);
  const move = (at: number, beyond: boolean) => {
    if (beyond && at >= a.length - tail) return at + b.length - a.length;
    if (at <= head) return at;
    if (at >= a.length - tail) return at + b.length - a.length;
    const after = bytes.decode(b);
    const find = (start: number, end: number, near: boolean) => {
      const words = bytes.decode(a.subarray(start, end));
      if (!words) return -1;
      let nearest = -1;
      for (let i = after.indexOf(words); i >= 0; i = after.indexOf(words, i + 1)) {
        if (nearest < 0 || Math.abs(i - start) < Math.abs(nearest - start)) nearest = i;
      }
      if (nearest < 0 || (near && Math.abs(nearest - start) > grown + NEARBY)) return -1;
      return nearest + at - start;
    };
    // The words on both sides, or else the rest of the line on one, as when
    // an item loses its marker and gains an empty line below.
    const line = (from: number, step: 1 | -1) => {
      let i = from;
      while (step > 0 ? i < a.length && a[i] !== 10 : i > 0 && a[i - 1] !== 10) i += step;
      return i;
    };
    // A few of them close by say more than all of them far away, since a
    // report can say the same in every chapter.
    for (const near of [true, false]) {
      for (const [start, end] of [
        [Math.max(0, at - AROUND), at + AROUND],
        [at, Math.min(line(at, 1), at + AROUND)],
        [Math.max(line(at, -1), at - AROUND), at],
      ] as const) {
        const i = find(start, end, near);
        if (i >= 0) return i;
      }
    }
    return head;
  };
  const from = move(keep.from, past);
  const to = move(keep.to, past && keep.to === keep.from);
  // What is selected can grow by what was put in and no more. If it did, one
  // end is at the same words somewhere else, and the next letter typed would
  // go over all that lies between.
  if (to >= from && to - from <= keep.to - keep.from + grown + NEARBY) return { from, to };
  const one = Math.abs(from - keep.from) < Math.abs(to - keep.to) ? from : to;
  return { from: one, to: one };
}

interface Window {
  backend: Backend;
  /** Edits and compiles, one after another. */
  queue: RefObject<Promise<unknown>>;
  textOf: (file: string) => Promise<string>;
  /** Takes new text the shell already has. */
  adopt: (file: string, text: string) => void;
}

/** Makes an edit in any file of the document. True when its answer is now this window's text. */
export type EditIn = (file: string, edit: Edit) => Promise<boolean>;

/** Edits to any file of the document, open in the editor or not, each in turn with the person's own. */
export function useEditIn({ backend, queue, textOf, adopt }: Window): EditIn {
  return useCallback(
    async (file, edit) => {
      if (visual?.file === file && visual.ready()) return (await visual.apply(edit)) === null;
      const done = queue.current.then(async () => {
        const before = await textOf(file);
        await backend.editorView(file, before);
        const view = await backend.editorEdit(file, edit);
        const now = await textOf(file);
        if (now !== before) {
          // Typed on meanwhile: the shell goes back to what the person has.
          await backend.setSource(file, now);
          return false;
        }
        adopt(file, view.source);
        return true;
      });
      queue.current = done.catch(() => undefined);
      return done;
    },
    [backend, queue, textOf, adopt],
  );
}

interface Asked {
  backend: Backend;
  textOf: (file: string) => Promise<string>;
  make: EditIn;
  /** What the person knows a file as. */
  nameOf: (file: string) => string;
  say: (text: string, tone?: Toast['tone'], urgent?: boolean, action?: Toast['action']) => void;
}

/** Makes the changes a connected assistant asks this window for. */
export function useAssistantEdits({ backend, textOf, make, say, nameOf }: Asked) {
  useEffect(() => {
    const link = backend.assistant;
    if (!link) return;
    let live = true;
    let stop: (() => void) | undefined;

    const undo = async (file: string, after: string) => {
      if ((await textOf(file)) !== after) say(`${nameOf(file)} has changed since, so nothing was undone. Undo in the editor steps back through every change.`);
      else if (await make(file, { op: 'undo' })) say('Your assistant’s change is undone.', 'success');
    };

    const asked = async ({ id, file }: { id: number; file: string }) => {
      const busy = () => visual?.file === file && visual.busy();
      const kept = !busy() && (await make(file, { op: 'assistant', id }).catch(() => false));
      await link.kept(id, kept, !kept && busy());
      if (!kept) return;
      const after = await textOf(file);
      say(`Your assistant changed ${nameOf(file)}. It is not saved yet.`, 'neutral', false, {
        label: 'Undo',
        run: () => void undo(file, after).catch((e: unknown) => say(e instanceof Error ? e.message : String(e), 'danger')),
      });
    };

    void link.onEdit((a) => void asked(a).catch(() => undefined)).then(
      (s) => {
        if (live) stop = s;
        else s();
      },
      () => undefined,
    );
    return () => {
      live = false;
      stop?.();
    };
  }, [backend, textOf, make, say, nameOf]);
}
