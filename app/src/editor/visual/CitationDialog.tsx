// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Citations (issue #21). The list comes from the bibliography files in the
// document's folder, read fresh each time the dialog opens, so an export
// from a reference manager that changed a moment ago is already there. A
// citation is written `@key`, which Typst formats in the chosen style.

import { useEffect, useMemo, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { cx } from '../../fairfold/cx.ts';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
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
  bibliography: Bibliography | null;
  /** The file's `#bibliography(...)` call, when it has one. */
  call: { call: SourceRange; style: string | null } | null;
  /** Sends one edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
}

const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

export function CitationDialog({ open, at, bibliography, call, apply, onClose }: Props) {
  const [filter, setFilter] = useState('');
  const [chosen, setChosen] = useState<string | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  const [styleNote, setStyleNote] = useState('');
  useEffect(() => {
    setFilter('');
    setChosen(null);
    setRefused(null);
    setStyleNote('');
  }, [open]);
  const entries = useMemo(() => bibliography?.entries ?? [], [bibliography]);
  const shown = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return f ? entries.filter((c) => `${c.key} ${c.title} ${c.authors} ${c.year ?? ''}`.toLowerCase().includes(f)) : entries;
  }, [entries, filter]);
  const pick = chosen && shown.some((c) => c.key === chosen) ? chosen : (shown[0]?.key ?? null);
  const go = async () => {
    if (!pick || at === null) return;
    const why = await apply({ op: 'insertReference', at, label: pick });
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
      title="Add a citation"
      description="Cite an entry from the bibliography files in this document’s folder. Typst writes it in the citation style."
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void go()} disabled={!pick}>
            Add citation
          </Button>
        </>
      }
    >
      {bibliography === null ? (
        <p className="text-sm text-muted">Reading the bibliography…</p>
      ) : entries.length === 0 ? (
        <p className="text-sm text-muted">No entries yet. Put a .bib or .yml bibliography file in the document’s folder, such as an export from your reference manager, and it shows here.</p>
      ) : (
        <>
          <label className="flex flex-col gap-1.5 text-sm font-semibold">
            Find
            <input
              data-autofocus
              type="search"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void go();
                }
              }}
              className={field}
            />
          </label>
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
      {bibliography?.problems.map((p) => (
        <p key={p} className="text-sm text-danger">
          {p}
        </p>
      ))}
      {bibliography && bibliography.styles.length > 0 && (
        <div className="flex flex-col gap-1.5 border-t border-divider pt-3 text-sm">
          {call ? (
            <label className="flex flex-col gap-1.5 font-semibold">
              Citation style for this document
              <select className={field} value={call.style ?? ''} onChange={(e) => e.target.value && void setStyle(e.target.value)}>
                {call.style === null && <option value="">Typst’s default (IEEE)</option>}
                {call.style !== null && !bibliography.styles.some((s) => s.name === call.style) && <option value={call.style}>{call.style}</option>}
                {bibliography.styles.map((s) => (
                  <option key={s.name} value={s.name}>
                    {s.label}
                  </option>
                ))}
              </select>
            </label>
          ) : (
            <p className="text-muted">This file has no bibliography list. Add one where it should print, such as #bibliography("refs.bib") at the end, in the Typst view; then the citation style can be chosen here.</p>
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
