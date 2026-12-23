// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Find and replace in the visual editor (#125): Ctrl+F opens it under the
// Insert bar. Enter finds the next match, Shift+Enter the one before, and
// Escape closes it with the match left selected in the text. In a document
// of several files it can look in all of them (#204): the matches are listed
// under it, and the next one may be in another file.

import { useCallback, useEffect, useRef, useState } from 'react';

import type { FoundIn } from '../../app/backend.ts';
import type { Search } from '../../app/useSearch.ts';
import { Button } from '../../fairfold/Button.tsx';
import { cx } from '../../fairfold/cx.ts';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const field = 'min-h-control w-52 rounded-md border border-divider bg-surface px-2 text-sm text-ink';

/** A place in one of the document's files, as a source byte. */
interface Spot {
  file: string;
  from: number;
}

export interface FindBarProps {
  editor: () => VisualEditorHandle | null;
  /** The file in the editor, and whether it is drawn there yet. */
  file: string;
  ready: boolean;
  /** Its text: what is listed is looked for again when it changes. */
  text: string;
  /** Looks in every file; left out when the document has one. */
  search?: Search | undefined;
  /** What a file is called here. */
  nameOf: (file: string) => string;
  onOpen: (file: string) => void;
  onClose: () => void;
  say: (text: string) => void;
}

export function FindBar({ editor, file, ready, text, search, nameOf, onOpen, onClose, say }: FindBarProps) {
  const [query, setQuery] = useState('');
  const [replacement, setReplacement] = useState('');
  const [matchCase, setMatchCase] = useState(false);
  const [at, setAt] = useState<{ count: number; index: number }>({ count: 0, index: 0 });
  const [everywhere, setEverywhere] = useState(false);
  const [found, setFound] = useState<FoundIn[]>([]);
  /** The match gone to last. */
  const [spot, setSpot] = useState<Spot | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const all = everywhere && search !== undefined;

  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);

  const go = useCallback(
    (index: number | 'cursor', q = query, mc = matchCase) => {
      const ed = editor();
      setAt(ed?.find(q, mc, index) ?? { count: 0, index: 0 });
      const sel = ed?.selection();
      setSpot(sel ? { file, from: sel.from } : null);
    },
    [editor, file, query, matchCase],
  );

  // Looked for again as the words or the writing change, after a pause.
  useEffect(() => {
    if (!all) return;
    let live = true;
    const timer = setTimeout(() => {
      search.find(query, matchCase).then(
        (f) => live && setFound(f),
        () => live && setFound([]),
      );
    }, 150);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [all, search, query, matchCase, text]);

  /** Where to go once the file it is in has been opened. */
  const wanted = useRef<Spot | null>(null);
  const land = useCallback(
    (to: Spot) => {
      editor()?.reveal(to.from, true);
      go('cursor');
    },
    [editor, go],
  );
  const goTo = (to: Spot) => {
    if (to.file === file && ready) return land(to);
    wanted.current = to;
    onOpen(to.file);
  };
  const drawn = useRef(file);
  useEffect(() => {
    if (!ready || drawn.current === file) return;
    drawn.current = file;
    // The editor draws the file in this same turn, after this bar.
    const frame = requestAnimationFrame(() => {
      const to = wanted.current;
      wanted.current = null;
      if (to?.file === file) land(to);
      else if (query) go('cursor');
    });
    return () => cancelAnimationFrame(frame);
  }, [ready, file, land, go, query]);

  const listed = found.flatMap((f) => f.matches.map((m) => ({ file: f.file, ...m })));
  const total = found.reduce((n, f) => n + f.count, 0);
  const indexOf = (s: Spot | null) => (s ? listed.findIndex((m) => m.file === s.file && m.from === s.from) : -1);
  const current = indexOf(spot);
  const count = all ? total : at.count;

  const step = (by: 1 | -1) => {
    if (!all) return go(at.index + by);
    if (listed.length === 0) return;
    // Enter pressed again while a file is being opened goes on from there.
    const now = indexOf(wanted.current ?? spot);
    let next = now + by;
    if (now < 0) {
      // From wherever the cursor is: on in this file, or into the one after.
      const order = found.findIndex((f) => f.file === file);
      const cursor = spot?.file === file ? spot.from : 0;
      const after = order < 0 ? 0 : listed.findIndex((m) => found.findIndex((f) => f.file === m.file) > order || (m.file === file && m.from >= cursor));
      next = by > 0 ? after : (after < 0 ? listed.length : after) - 1;
    }
    goTo(listed[((next % listed.length) + listed.length) % listed.length]!);
  };
  const close = () => {
    editor()?.endFind();
    onClose();
    requestAnimationFrame(() => editor()?.focus());
  };
  const status = !query ? '' : count === 0 ? 'No matches' : all ? `${current >= 0 ? `${current + 1} of ` : ''}${total} in ${found.length} ${found.length === 1 ? 'file' : 'files'}` : `${at.index + 1} of ${at.count}`;
  const none = count === 0 || undefined;

  return (
    <div
      role="search"
      aria-label="Find and replace"
      className="border-b border-divider"
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          close();
        }
      }}
    >
      <div className="flex flex-wrap items-center gap-2 px-7 py-1.5">
        <input
          ref={input}
          aria-label="Find"
          placeholder="Find"
          value={query}
          className={field}
          onChange={(e) => {
            setQuery(e.target.value);
            go('cursor', e.target.value);
          }}
          onKeyDown={(e) => {
            if (e.key !== 'Enter') return;
            e.preventDefault();
            step(e.shiftKey ? -1 : 1);
          }}
        />
        <span aria-live="polite" className="min-w-20 text-sm text-muted">
          {status}
        </span>
        <Button variant="quiet" onClick={() => step(-1)} aria-disabled={none} aria-keyshortcuts="Shift+Enter">
          Previous
        </Button>
        <Button variant="quiet" onClick={() => step(1)} aria-disabled={none} aria-keyshortcuts="Enter">
          Next
        </Button>
        <label className="flex items-center gap-1.5 text-sm">
          <input
            type="checkbox"
            checked={matchCase}
            onChange={(e) => {
              setMatchCase(e.target.checked);
              go('cursor', query, e.target.checked);
            }}
          />
          Match case
        </label>
        {search && (
          <label className="flex items-center gap-1.5 text-sm">
            <input type="checkbox" checked={everywhere} onChange={(e) => setEverywhere(e.target.checked)} />
            Every file
          </label>
        )}
        <input aria-label="Replace with" placeholder="Replace with" value={replacement} className={field} onChange={(e) => setReplacement(e.target.value)} />
        <Button
          variant="quiet"
          aria-disabled={none}
          onClick={async () => {
            const ed = editor();
            const sel = ed?.selection();
            if (!ed || !sel || count === 0 || wanted.current) return;
            // With no match of this file selected, the first press goes to one.
            if (at.count === 0 || (all && current < 0)) return step(1);
            await ed.replaceMatch(query, replacement, matchCase);
            // On past the new words, which may have the old ones in them.
            const from = sel.from + new TextEncoder().encode(replacement).length;
            const now = all ? await search.find(query, matchCase) : [];
            setFound(now);
            const order = (f: string) => now.findIndex((x) => x.file === f);
            const rest = now.flatMap((f) => f.matches.map((m) => ({ file: f.file, from: m.from })));
            const next = order(file) < 0 ? undefined : rest.find((m) => order(m.file) > order(file) || (m.file === file && m.from >= from));
            if (all && (next ?? rest[0])) goTo((next ?? rest[0])!);
            else land({ file, from });
          }}
        >
          Replace
        </Button>
        <Button
          variant="quiet"
          aria-disabled={none}
          onClick={async () => {
            const ed = editor();
            if (!ed || count === 0) return;
            if (all) {
              await search.replaceAll(query, replacement, matchCase);
            } else {
              const refused = await ed.apply({ op: 'replaceAll', query, text: replacement, matchCase });
              if (!refused) say(count === 1 ? 'Replaced 1 match.' : `Replaced ${count} matches.`);
            }
            go('cursor');
          }}
        >
          Replace all
        </Button>
        <Button variant="quiet" onClick={close} aria-keyshortcuts="Escape">
          Close
        </Button>
      </div>
      {all && query && found.length > 0 && (
        <div role="region" aria-label="Matches" className="max-h-56 overflow-y-auto border-t border-divider bg-canvas/40 px-7 py-2">
          {found.map((f) => (
            <section key={f.file} aria-label={nameOf(f.file)} className="mb-2 last:mb-0">
              <h2 className="text-xs font-semibold text-muted">
                {nameOf(f.file)} ({f.count})
              </h2>
              <ul>
                {f.matches.map((m) => {
                  const here = spot?.file === f.file && spot.from === m.from;
                  return (
                    <li key={m.from}>
                      <button type="button" aria-current={here || undefined} onClick={() => goTo({ file: f.file, from: m.from })} className={cx('block w-full truncate rounded-sm px-2 py-1 text-left text-sm', here ? 'bg-accent-soft' : 'hover:bg-sunken')}>
                        {m.before}
                        <mark className="bg-transparent font-semibold text-inherit underline">{m.words}</mark>
                        {m.after}
                      </button>
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
          {total > listed.length && <p className="px-2 text-sm text-muted">The first {listed.length} are listed. Replace all changes every one.</p>}
        </div>
      )}
    </div>
  );
}
