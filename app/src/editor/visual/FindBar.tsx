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

/** How long `text` is in the file, in bytes. */
const size = (text: string) => new TextEncoder().encode(text).length;

/** A place in one of the document's files, as a source byte. */
interface Spot {
  file: string;
  from: number;
}

/** What was looked for, kept while the document is open (#221). */
export interface LastFind {
  query: string;
  matchCase: boolean;
  everywhere: boolean;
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
  /** Opens a file, and answers whether it could. */
  onOpen: (file: string) => Promise<boolean>;
  onClose: () => void;
  say: (text: string) => void;
  last?: { current: LastFind };
}

export function FindBar({ editor, file, ready, text, search, nameOf, onOpen, onClose, say, last }: FindBarProps) {
  const [query, setQuery] = useState(last?.current.query ?? '');
  const [replacement, setReplacement] = useState('');
  const [matchCase, setMatchCase] = useState(last?.current.matchCase ?? false);
  const [at, setAt] = useState<{ count: number; index: number }>({ count: 0, index: 0 });
  const [everywhere, setEverywhere] = useState(last?.current.everywhere ?? false);
  const [found, setFound] = useState<FoundIn[]>([]);
  /** The match gone to last. */
  const [spot, showSpot] = useState<Spot | null>(null);
  /** The same, known at once: a key can be pressed before the bar is drawn again. */
  const gone = useRef<Spot | null>(null);
  const setSpot = useCallback((to: Spot | null) => {
    gone.current = to;
    showSpot(to);
  }, []);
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
    [editor, file, query, matchCase, setSpot],
  );

  useEffect(() => {
    if (last) last.current = { query, matchCase, everywhere };
  }, [last, query, matchCase, everywhere]);
  // The words from last time are looked for as if they were typed again.
  const again = useRef(query !== '');
  useEffect(() => {
    if (!again.current || !ready) return;
    again.current = false;
    go('cursor');
  }, [ready, go]);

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
  /** How many files are being opened, so a file someone else opened can be told from ours. */
  const opening = useRef(0);
  /** Goes to the first match in this file from `from` on. */
  const goFrom = useCallback(
    (from: number) => {
      editor()?.reveal(from, 'quiet');
      go('cursor');
    },
    [editor, go],
  );
  const land = useCallback(
    (to: Spot) => {
      const ed = editor();
      goFrom(to.from);
      if (ed?.selection()?.from === to.from) return;
      // Words the editor does not show, as in a footnote: the cursor stays beside them.
      ed?.reveal(to.from, 'quiet');
      setSpot(to);
    },
    [editor, goFrom, setSpot],
  );
  const goTo = async (to: Spot) => {
    if (to.file === file && ready) {
      wanted.current = null;
      return land(to);
    }
    wanted.current = to;
    opening.current++;
    const opened = await onOpen(to.file);
    opening.current--;
    if (!opened && wanted.current === to) wanted.current = null;
  };
  useEffect(() => {
    if (wanted.current && wanted.current.file !== file && opening.current === 0) wanted.current = null;
  }, [file]);
  const drawn = useRef(file);
  useEffect(() => {
    if (!ready || drawn.current === file) return;
    drawn.current = file;
    // The editor draws the file in this same turn, after this bar.
    const frame = requestAnimationFrame(() => {
      const to = wanted.current;
      if (to?.file === file) {
        wanted.current = null;
        land(to);
      } else if (query) go('cursor');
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
    const here = gone.current;
    const now = indexOf(wanted.current ?? here);
    let next = now + by;
    if (now < 0) {
      // From wherever the cursor is: on in this file, or into the one after.
      const order = found.findIndex((f) => f.file === file);
      const cursor = here?.file === file ? here.from : 0;
      const after = order < 0 ? 0 : listed.findIndex((m) => found.findIndex((f) => f.file === m.file) > order || (m.file === file && m.from >= cursor));
      next = by > 0 ? after : (after < 0 ? listed.length : after) - 1;
    }
    void goTo(listed[((next % listed.length) + listed.length) % listed.length]!);
  };
  const replaceOne = async () => {
    const ed = editor();
    const sel = ed?.selection();
    if (!ed || !sel || count === 0 || wanted.current) return;
    if (!all) {
      await ed.replaceMatch(query, replacement, matchCase);
      // On past the new words, which may have the old ones in them.
      return goFrom(sel.from + size(replacement));
    }
    const match = listed[current];
    // With no match of this file chosen, the first press goes to one.
    if (!match || match.file !== file) return step(1);
    // What is listed may be older than the writing.
    if (new TextDecoder().decode(new TextEncoder().encode(text).slice(match.from, match.to)) !== match.words) return;
    if (await ed.apply({ op: 'replaceText', from: match.from, to: match.to, text: replacement })) return;
    const written = ed.source();
    const now = await search.find(query, matchCase);
    // Someone who went back to writing meanwhile is left there.
    if (editor()?.source() !== written || document.activeElement?.closest('.ProseMirror')) return;
    setFound(now);
    // The files keep their order, also when this one has no match left.
    const order = (f: string) => found.findIndex((x) => x.file === f);
    const from = match.from + size(replacement);
    const rest = now.flatMap((f) => f.matches.map((m) => ({ file: f.file, from: m.from })));
    const next = rest.find((m) => order(m.file) > order(file) || (m.file === file && m.from >= from)) ?? rest[0];
    if (next) await goTo(next);
    else goFrom(from);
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
          onClick={() => void replaceOne()}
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
        <div role="region" aria-label="Matches" className="max-h-[min(14rem,19vh)] overflow-y-auto border-t border-divider bg-canvas/40 px-7 py-2">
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
                      <button type="button" aria-current={here || undefined} onClick={() => void goTo({ file: f.file, from: m.from })} className={cx('block w-full truncate rounded-sm px-2 py-1 text-left text-sm', here ? 'bg-accent-soft' : 'hover:bg-sunken')}>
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
