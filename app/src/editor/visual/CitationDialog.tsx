// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Citations (issue #21). The list comes from the bibliography files in the
// document's folder, read fresh each time the dialog opens, so an export
// from a reference manager that changed a moment ago is already there. A
// citation is written `@key`, which Typst formats in the chosen style.

import { useEffect, useMemo, useRef, useState } from 'react';

import type { Backend, ZoteroAnswer, ZoteroItem } from '../../app/backend.ts';
import { Button } from '../../fairfold/Button.tsx';
import { cx } from '../../fairfold/cx.ts';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import type { Changing } from './InsertTools.tsx';
import { citationLabel } from './model.ts';
import type { Citation, Edit, SourceRange } from './model.ts';

export interface Bibliography {
  entries: Citation[];
  /** Citation styles Typst has built in. */
  styles: { name: string; label: string }[];
  /** Bibliography files that could not be read, and why. */
  problems: string[];
}

interface Props {
  open: boolean;
  /** Where the citation goes, in source bytes. */
  at: number | null;
  /** The citation to change, in source bytes, and the entry it cites now. */
  change?: Changing | null;
  bibliography: Bibliography | null;
  /** The file's `#bibliography(...)` call, when it has one. */
  call: { call: SourceRange; style: string | null } | null;
  /** Asks for a bibliography file and copies it into the folder; whether one came. */
  addFile?: () => Promise<boolean>;
  /** Another file that holds the document's bibliography, for an entry of `file`. */
  elsewhere?: Backend['bibliographyElsewhere'];
  /** Zotero on this computer, where the shell can reach it. */
  zotero?: Backend['zotero'];
  /** The file being written in. */
  file?: string | null;
  say?: (text: string) => void;
  /** Sends one edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
}

const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

function Find({ value, onChange, onEnter }: { value: string; onChange: (words: string) => void; onEnter: () => void }) {
  return (
    <label className="flex flex-col gap-1.5 text-sm font-semibold">
      Find
      <input
        data-autofocus
        type="search"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            onEnter();
          }
        }}
        className={field}
      />
    </label>
  );
}

/** A Zotero item's address, unique across libraries. */
const idOf = (i: ZoteroItem) => `${i.library}/${i.item}`;

/** Why Zotero has nothing to show, and what to do about it. */
const SHUT = {
  closed: 'Zotero is not open. Start it on this computer, then search again.',
  notAllowed: 'Zotero is open but not letting other programs read it. In Zotero’s settings, under Advanced, tick “Allow other applications on this computer to communicate with Zotero”, then search again.',
};

export function CitationDialog({ open, at, change = null, bibliography, call, addFile, elsewhere, zotero, file, say, apply, onClose }: Props) {
  const [filter, setFilter] = useState('');
  const [chosen, setChosen] = useState<string | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  const [styleNote, setStyleNote] = useState('');
  /** Looking in Zotero rather than the document. It stays as it was last left. */
  const [inZotero, setInZotero] = useState(false);
  const [answer, setAnswer] = useState<ZoteroAnswer | null>(null);
  const [again, setAgain] = useState(0);
  const [adding, setAdding] = useState(false);
  const live = zotero !== undefined && inZotero;
  useEffect(() => {
    if (!open || !zotero || !inZotero) return;
    let current = true;
    setAnswer(null);
    const timer = setTimeout(() => {
      zotero.search(filter).then(
        (found) => current && setAnswer(found),
        (e: unknown) => {
          if (!current) return;
          setAnswer({ state: 'ready', items: [] });
          setRefused(e instanceof Error ? e.message : String(e));
        },
      );
    }, 200);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [open, zotero, inZotero, filter, again]);
  /** Which opening this is, so that an answer to a closed one does nothing. */
  const opening = useRef(0);
  useEffect(() => {
    setFilter('');
    setAnswer(null);
    setAdding(false);
    setChosen(null);
    if (open && change) {
      setChosen(change.now);
      setInZotero(false);
    }
    setRefused(null);
    setStyleNote('');
    return () => {
      opening.current += 1;
    };
  }, [open, change]);
  const entries = useMemo(() => bibliography?.entries ?? [], [bibliography]);
  const shown = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return f ? entries.filter((c) => `${c.key} ${c.title} ${c.authors} ${c.year ?? ''}`.toLowerCase().includes(f)) : entries;
  }, [entries, filter]);
  // One whose entry is missing is not moved to the first of these.
  const first = change && filter.trim() === '' ? null : (shown[0]?.key ?? null);
  const pick = chosen && shown.some((c) => c.key === chosen) ? chosen : first;
  const cited = (label: string, where: { file?: string } = {}): Edit => (change ? { op: 'pointReference', from: change.from, to: change.to, label, ...where } : { op: 'insertReference', at: at ?? 0, label, ...where });
  const items = answer?.state === 'ready' ? answer.items : [];
  const item = items.find((i) => idOf(i) === chosen) ?? items[0];
  /** Writes the citation, and has the document read the file its entry is in. */
  const write = async (key: string, from: string, held: { file: string; reads: boolean } | null) => {
    // The bibliography is in this file, or nowhere yet: the edit sees to it.
    const here = call !== null || held === null;
    const why = await apply(cited(key, here ? { file: from } : {}));
    if (why) return setRefused(why);
    if (!here && !held?.reads) say?.(`Add "/${from}" to the bibliography in ${held?.file}, so that the citation finds its entry.`);
    onClose();
  };
  const cite = async () => {
    if (!zotero || !item || at === null || adding) return;
    const asked = opening.current;
    setAdding(true);
    setRefused(null);
    try {
      const added = await zotero.add(item, file ?? '');
      // Closed while Zotero was answering: the person changed their mind.
      if (asked !== opening.current) return;
      await write(added.key, added.file, added.elsewhere);
    } catch (e) {
      if (asked === opening.current) setRefused(e instanceof Error ? e.message : String(e));
    } finally {
      if (asked === opening.current) setAdding(false);
    }
  };
  const go = async () => {
    if (live) return cite();
    if (!pick || at === null) return;
    if (change && pick === change.now) return onClose();
    const from = entries.find((c) => c.key === pick)?.file;
    if (!from || !elsewhere) {
      const why = await apply(cited(pick));
      return why ? setRefused(why) : onClose();
    }
    const asked = opening.current;
    const held = await elsewhere(file ?? '', from).catch(() => null);
    if (asked === opening.current) await write(pick, from, held);
  };
  const add = async () => {
    try {
      if (await addFile?.()) setRefused(null);
    } catch (e) {
      setRefused(`That file could not be added: ${e instanceof Error ? e.message : String(e)}`);
    }
  };
  const remove = async () => {
    if (!change) return;
    const why = await apply({ op: 'deleteRange', from: change.from, to: change.to });
    if (why) setRefused(why);
    else onClose();
  };
  const setStyle = async (name: string) => {
    if (!call) return;
    const why = await apply({ op: 'setArg', from: call.call.start, to: call.call.end, name: 'style', value: JSON.stringify(name) });
    setStyleNote(why ?? 'Style changed. The page redraws in it.');
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={change ? 'Change the citation' : 'Add a citation'}
      description={live ? 'Cite an item from Zotero on this computer. The document keeps a copy, and follows what you change in Zotero.' : 'Cite an entry from the bibliography files in this document’s folder. Typst writes it in the citation style.'}
      wide
      actions={
        <>
          {change && (
            <Button className="mr-auto" onClick={() => void remove()}>
              Remove citation
            </Button>
          )}
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void go()} disabled={live ? !item || adding : !pick}>
            {change ? 'Save citation' : 'Add citation'}
          </Button>
        </>
      }
    >
      {zotero && (
        <fieldset className="flex flex-wrap items-center gap-x-5 text-sm">
          <legend className="sr-only">Look in</legend>
          {[
            { id: false, label: 'This document' },
            { id: true, label: 'Zotero' },
          ].map((s) => (
            <label key={s.label} className="flex min-h-9 cursor-pointer items-center gap-2 font-semibold">
              <input
                type="radio"
                name="source"
                checked={inZotero === s.id}
                onChange={() => {
                  setInZotero(s.id);
                  setChosen(null);
                  setRefused(null);
                }}
              />
              {s.label}
            </label>
          ))}
        </fieldset>
      )}
      {live ? (
        <>
          <Find value={filter} onChange={setFilter} onEnter={() => void go()} />
          <div role="status" className="text-sm text-muted">
            {answer === null ? 'Looking in Zotero…' : answer.state !== 'ready' ? SHUT[answer.state] : items.length === 0 && !refused ? 'Nothing in Zotero matches.' : ''}
          </div>
          {answer && answer.state !== 'ready' && (
            <div>
              <Button onClick={() => setAgain((n) => n + 1)}>Search again</Button>
            </div>
          )}
          {items.length > 0 && (
            <fieldset className="flex max-h-72 flex-col gap-0.5 overflow-y-auto">
              <legend className="sr-only">What to cite</legend>
              {items.map((i) => (
                <label key={idOf(i)} className={cx('flex cursor-pointer items-baseline gap-2 rounded-md px-2 py-1.5 text-sm', item === i && 'bg-accent-soft')}>
                  <input type="radio" name="entry" checked={item === i} onChange={() => setChosen(idOf(i))} />
                  <span className="font-semibold whitespace-nowrap">{[i.authors, i.year].filter(Boolean).join(' ') || 'No author'}</span>
                  <span className="min-w-0 flex-1 truncate">{i.title}</span>
                  {i.group && <span className="text-xs text-muted">{i.group}</span>}
                </label>
              ))}
            </fieldset>
          )}
        </>
      ) : bibliography === null ? (
        <p className="text-sm text-muted">Reading the bibliography…</p>
      ) : entries.length === 0 ? (
        <p className="text-sm text-muted">No entries yet. Add a .bib or .yml bibliography file, such as an export from your reference manager.</p>
      ) : (
        <>
          <Find value={filter} onChange={setFilter} onEnter={() => void go()} />
          <fieldset className="flex max-h-72 flex-col gap-0.5 overflow-y-auto">
            <legend className="sr-only">What to cite</legend>
            {shown.length === 0 && <p className="text-sm text-muted">Nothing matches.</p>}
            {shown.map((c) => (
              <label key={`${c.file}:${c.key}`} className={cx('flex cursor-pointer items-baseline gap-2 rounded-md px-2 py-1.5 text-sm', pick === c.key && 'bg-accent-soft')}>
                <input type="radio" name="entry" checked={pick === c.key} onChange={() => setChosen(c.key)} />
                <span className="font-semibold whitespace-nowrap">{citationLabel(c)}</span>
                <span className="min-w-0 flex-1 truncate">{c.title}</span>
                <code className="text-xs text-muted">@{c.key}</code>
              </label>
            ))}
          </fieldset>
        </>
      )}
      {addFile && !live && (
        <div>
          <Button onClick={() => void add()}>Add a file</Button>
        </div>
      )}
      {bibliography?.problems.map((p) => (
        <p key={p} className="text-sm text-danger">
          {p}
        </p>
      ))}
      {bibliography && bibliography.styles.length > 0 && (call || !live) && (
        <div className="flex flex-col gap-1.5 border-t border-divider pt-3 text-sm">
          {call ? (
            <label className="flex flex-col gap-1.5 font-semibold">
              Citation style for this document
              <select className={field} value={call.style ?? ''} onChange={(e) => e.target.value && void setStyle(e.target.value)}>
                {call.style === null && <option value="">IEEE (the usual)</option>}
                {call.style !== null && !bibliography.styles.some((s) => s.name === call.style) && <option value={call.style}>{call.style}</option>}
                {bibliography.styles.map((s) => (
                  <option key={s.name} value={s.name}>
                    {s.label}
                  </option>
                ))}
              </select>
            </label>
          ) : (
            <p className="text-muted">{elsewhere ? 'This file has no list of references yet. Unless another part of the document has one, your first citation adds it at the end, and the citation style can then be chosen here.' : 'This file has no bibliography list. Add one where it should print, such as #bibliography("refs.bib") at the end, in the Typst view; then the citation style can be chosen here.'}</p>
          )}
          <span role="status" className="text-muted">
            {styleNote}
          </span>
        </div>
      )}
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
