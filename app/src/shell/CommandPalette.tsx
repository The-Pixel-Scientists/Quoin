// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Find anything: a file in the document or an action, by typing part of its
// name. Ctrl+K, or Cmd+K on a Mac, opens it from anywhere. It is a dialog
// with a combobox and a list: the arrow keys move, Enter chooses and Escape
// closes.

import { Dialog } from 'radix-ui';
import { useEffect, useId, useMemo, useRef, useState } from 'react';
import type { RefObject } from 'react';

import { cx } from '../fairfold/cx.ts';
import { setSchemeChoice } from '../fairfold/scheme/colourScheme.ts';
import type { Place } from '../guide/useGuide.ts';
import { TEXT_FILE, basicFiles, fileNames, useStore } from '../app/store.tsx';
import { Icon, Kbd } from '../ui/icons.tsx';
import type { IconName } from '../ui/icons.tsx';
import { AROUND, gist, nearly, plain } from './words.ts';

export interface Command {
  id: string;
  group: string;
  title: string;
  detail?: string;
  icon?: IconName;
  /** Extra words it answers to. */
  words?: string;
  /** Its shortcut, shown at the end of its row (principle 3). */
  keys?: string[];
  /** It says what to do first, such as to click a picture. */
  later?: true;
  run: () => void;
}

/**
 * A simple score: every typed word must start a word in the text, or appear
 * in it. One that starts a word counts for more, so "graph" finds a chart
 * ahead of a paragraph.
 */
export function score(text: string, query: string): number {
  const q = plain(query);
  if (!q) return query.trim() ? 0 : 1;
  const t = ` ${plain(text)}`;
  const whole = (words: string) => (t.startsWith(` ${words}`) ? 12 : t.includes(` ${words}`) ? 8 : 0);
  // The whole phrase, as typed, counts for most. "Tables" is after what is
  // done to a table too, though less so than what has that very word.
  let total = whole(q) || (q.length > 3 && q.endsWith('s') ? whole(q.slice(0, -1)) / 2 : 0);
  for (const part of q.split(' ')) {
    if (t.includes(part)) total += t.startsWith(` ${part}`) ? 3 : t.includes(` ${part}`) ? 2 : 1;
    else if (part.length > 3 && part.endsWith('s') && t.includes(` ${part.slice(0, -1)}`)) total += 1.5;
    else return 0;
  }
  return total;
}

/** `score` for the gist of `query`. The words round it count where they are there: "a new page" is a page break. */
function gistScore(text: string, query: string): number {
  const words = new Set(plain(text).split(' '));
  const met = score(text, gist(query));
  return met && met + plain(query).split(' ').filter((w) => w.length > 1 && AROUND.has(w) && words.has(w)).length;
}

/** How well a slip of the finger, or "tables" for a table, fits the words of `text`. */
function nearScore(text: string, query: string): number {
  const words = plain(text).split(' ');
  let total = 0;
  for (const part of plain(gist(query)).split(' ')) {
    const exact = words.some((w) => w.startsWith(part));
    if (!exact && !(part.length > 3 && words.some((w) => nearly(part, w)))) return 0;
    total += exact ? 2 : 1;
  }
  return total;
}

/** What `query` finds, the best first: as it is typed, else without the words round it, else nearly so. */
export function found(commands: readonly Command[], query: string): Command[] {
  const by = (fits: typeof score) =>
    commands
      .map((c) => ({ c, s: fits(c.title, query) * 3 + fits(`${c.title} ${c.detail ?? ''} ${c.words ?? ''}`, query) }))
      // What can be done now comes before what fits about as well and cannot be yet.
      .map((x) => (x.c.later ? { ...x, s: x.s * 0.75 } : x))
      .filter((x) => x.s > 0)
      .sort((a, b) => b.s - a.s)
      .slice(0, 30)
      .map((x) => x.c);
  if (!plain(query)) return [];
  for (const fits of [score, gistScore, nearScore]) {
    const some = by(fits);
    if (some.length > 0) return some;
  }
  return [];
}

const NONE: readonly string[] = [];

/** How many answers from the guide stand after what can be done. */
const FROM_GUIDE = 3;

/** `pinned` names commands shown first, before anything is typed (the workspace preset's, issue #42). */
export function CommandPalette({ tools, open, onOpenChange, actions, pinned = NONE, onGuide }: { /** Opens the guide at an answer. */ onGuide?: (place: Place) => void; /** What can be done to the writing, as it is when this opens. */ tools?: RefObject<Command[]>; open: boolean; onOpenChange: (open: boolean) => void; actions: Command[]; pinned?: readonly string[] }) {
  const { doc, chapters, visit, prefs } = useStore();
  const expert = prefs.mode === 'expert';
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  /** The box says which choice Enter takes. Not as it opens: on Linux, Orca is silent about a box that already points at something. */
  const [pointing, setPointing] = useState(false);
  useEffect(() => {
    if (!open) return;
    const soon = setTimeout(() => setPointing(true), 600);
    return () => {
      clearTimeout(soon);
      setPointing(false);
      // Afresh the next time, whichever way it closes: its own keys, a
      // choice, or the shortcut that opened it.
      setQuery('');
      setActive(0);
    };
  }, [open]);
  // The guide's pages are read in the first time this opens.
  const [guide, setGuide] = useState<(typeof import('../guide/pages.ts') & typeof import('../guide/search.ts')) | null>(null);
  useEffect(() => {
    if (!open || guide) return;
    let live = true;
    void Promise.all([import('../guide/pages.ts'), import('../guide/search.ts')]).then(([p, s]) => live && setGuide({ ...p, ...s }));
    return () => {
      live = false;
    };
  }, [open, guide]);
  const listId = useId();
  const list = useRef<HTMLUListElement>(null);
  // Where focus was, such as the text being written, to go back to on
  // closing (#126). Radix only returns focus to its own trigger.
  const opener = useRef<Element | null>(null);
  // Followed while closed: by the time an effect runs on opening, Radix
  // has already moved focus into the palette.
  useEffect(() => {
    if (open) return;
    // Its own box has the focus just before this stops following and just
    // after it starts again, and is no place to go back to (#168).
    const note = (on: EventTarget | null) => {
      if (on instanceof Element && !on.closest('[data-palette]')) opener.current = on;
    };
    note(document.activeElement);
    const moved = (e: FocusEvent) => note(e.target);
    document.addEventListener('focusin', moved);
    return () => document.removeEventListener('focusin', moved);
  }, [open]);

  const commands = useMemo<Command[]>(() => {
    const looks: Command[] = [
      { id: 'scheme-dark', group: 'Actions', title: 'Use the dark appearance', icon: 'chevron', words: 'dark mode black theme night', run: () => setSchemeChoice('dark') },
      { id: 'scheme-light', group: 'Actions', title: 'Use the light appearance', icon: 'chevron', words: 'light mode white theme day', run: () => setSchemeChoice('light') },
      { id: 'scheme-device', group: 'Actions', title: "Follow the device's appearance", icon: 'chevron', words: 'dark light mode automatic theme system', run: () => setSchemeChoice('device') },
    ];
    const nameOf = doc && !expert ? fileNames(doc, chapters) : (f: string) => f;
    const files: Command[] = (!doc ? [] : expert ? doc.files : basicFiles(doc, chapters))
      .filter((f) => TEXT_FILE.test(f))
      .map((f) => ({ id: `f-${f}`, group: 'Files', title: nameOf(f), words: f, icon: f.endsWith('.typ') ? 'text' : 'file', run: () => visit(f) }));
    return [...actions, ...(open ? (tools?.current ?? []) : []), ...looks, ...files];
  }, [open, tools, actions, doc, chapters, visit, expert]);

  const shown = useMemo(() => {
    if (!query.trim()) {
      const top = pinned.flatMap((id) => commands.filter((c) => c.id === id)).map((c) => ({ ...c, group: 'Pinned' }));
      return [...top, ...commands.filter((c) => !pinned.includes(c.id)).slice(0, 16)];
    }
    const some = found(commands, query);
    // What the guide says goes under what can be done, where the words are really in it.
    const said = guide && onGuide && plain(query).length > 2 ? guide.searchGuide(guide.passages(), query, some.length > 0 ? FROM_GUIDE : 10, true) : [];
    return [...some, ...said.map((p): Command => ({ id: `guide-${p.page}-${p.at}`, group: 'In the guide', title: p.title, detail: p.pageTitle === p.title ? undefined : p.pageTitle, icon: 'info', run: () => onGuide?.({ page: p.page, at: p.at }) }))];
  }, [commands, query, pinned, guide, onGuide]);

  const choose = (c: Command | undefined) => {
    if (!c) return;
    onOpenChange(false);
    c.run();
  };

  const moveTo = (i: number) => {
    setPointing(true);
    setActive(i);
    list.current?.querySelector(`[data-index="${i}"]`)?.scrollIntoView({ block: 'nearest' });
  };

  let lastGroup = '';

  return (
    <Dialog.Root
      open={open}
      onOpenChange={onOpenChange}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 animate-fade bg-[rgb(10_11_13/0.35)]" />
        <Dialog.Content
          data-palette
          aria-describedby={undefined}
          onCloseAutoFocus={(event) => {
            const back = opener.current;
            if (!(back instanceof HTMLElement) || !back.isConnected) return;
            event.preventDefault();
            // A command may have moved focus on purpose, or opened a dialog; leave that be.
            requestAnimationFrame(() => {
              const now = document.activeElement;
              if (!now || now === document.body) back.focus({ preventScroll: true });
            });
          }}
          className="fixed top-[14vh] left-1/2 z-50 flex max-h-[68vh] w-[min(40rem,calc(100%-2rem))] -translate-x-1/2 animate-rise flex-col overflow-hidden rounded-lg border border-divider bg-surface shadow-(--shadow-overlay)">
          <Dialog.Title className="sr-only">Find anything</Dialog.Title>
          <div className="flex items-center gap-3 border-b border-divider px-4">
            <Icon name="search" className="size-5 text-muted" />
            <input
              autoFocus
              role="combobox"
              aria-expanded="true"
              aria-controls={listId}
              aria-activedescendant={(pointing || query) && shown[active] ? `${listId}-${shown[active].id}` : undefined}
              aria-label="Find a file or an action"
              placeholder="Find a file or an action"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setActive(0);
              }}
              onKeyDown={(e) => {
                if (e.key === 'ArrowDown') {
                  e.preventDefault();
                  moveTo(Math.min(shown.length - 1, active + 1));
                } else if (e.key === 'ArrowUp') {
                  e.preventDefault();
                  moveTo(Math.max(0, active - 1));
                } else if (e.key === 'Enter') {
                  e.preventDefault();
                  choose(shown[active]);
                }
              }}
              className="min-h-14 flex-1 bg-transparent text-lg outline-none placeholder:text-muted"
            />
            <Kbd>Esc</Kbd>
          </div>
          <ul ref={list} id={listId} role="listbox" aria-label="Matches" className="min-h-0 flex-1 overflow-y-auto p-2">
            {shown.map((c, i) => {
              const heading = c.group !== lastGroup;
              lastGroup = c.group;
              return (
                <li key={c.id} role="presentation">
                  {heading && (
                    <p role="presentation" className="px-3 pt-2.5 pb-1 text-xs font-semibold tracking-wide text-muted uppercase">
                      {c.group}
                    </p>
                  )}
                  <div
                    id={`${listId}-${c.id}`}
                    role="option"
                    aria-selected={i === active}
                    data-index={i}
                    onMouseMove={() => i !== active && setActive(i)}
                    onClick={() => choose(c)}
                    className={cx('flex cursor-pointer items-center gap-3 rounded-md px-3 py-2', i === active && 'bg-accent-soft')}
                  >
                    {c.icon && <Icon name={c.icon} className="text-muted" />}
                    <span className="font-medium whitespace-nowrap">{c.title}</span>
                    {c.detail && <span className="truncate text-sm text-muted">{c.detail}</span>}
                    <span className="ml-auto flex shrink-0 items-center gap-2">
                      {c.keys && (
                        <span className="flex gap-0.5" aria-label={`Shortcut ${c.keys.join(' ')}`}>
                          {c.keys.map((k) => (
                            <Kbd key={k}>{k}</Kbd>
                          ))}
                        </span>
                      )}
                      {i === active && <Icon name="chevron" className="text-muted" />}
                    </span>
                  </div>
                </li>
              );
            })}
          </ul>
          {/* Beside the list, which may hold only what can be chosen. Read out as it appears. */}
          <p role="status" className={cx(shown.length === 0 && 'px-3 pt-4 pb-10 text-center text-muted')}>
            {/* What is done to the writing goes as it closes, and is no news. */}
            {open && shown.length === 0 && `Nothing matches “${query}”.`}
          </p>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
