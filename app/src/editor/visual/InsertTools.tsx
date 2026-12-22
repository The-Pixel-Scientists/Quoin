// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Footnotes, cross-references, links and names in the visual editor
// (issue #19). Each dialog asks for one thing and sends one edit; the shell
// writes the Typst. Numbers are never written: Typst counts footnotes,
// headings and figures when it draws the page, so they follow any change.

import { useEffect, useMemo, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { cx } from '../../fairfold/cx.ts';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import type { Edit, RefTarget } from './model.ts';

/** What is being asked for. */
export type Asking = 'footnote' | 'reference' | 'citation' | 'link' | 'math' | 'data' | 'comment' | 'name';

/** Where the cursor was when the dialog opened, in source bytes. */
export interface At {
  from: number;
  to: number;
  /** The block to name, for `name`. */
  block: number | null;
  /** What naming would name, for `name`, and the words it would start from. */
  naming?: { kind: RefTarget['kind']; text: string } | null;
}

const KIND_WORD: Record<RefTarget['kind'], string> = { heading: 'Heading', figure: 'Figure', table: 'Table', equation: 'Equation', other: 'Label' };
const PREFIX: Record<RefTarget['kind'], string> = { heading: '', figure: 'fig:', table: 'tab:', equation: 'eq:', other: '' };

/** A name made from some words: `Getting started` becomes `getting-started`. */
export function suggestName(kind: RefTarget['kind'], text: string, taken: string[]): string {
  const slug =
    text
      .normalize('NFKD')
      .replace(/[\u0300-\u036f]/g, '')
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .split('-')
      .slice(0, 4)
      .join('-') || kind;
  const base = `${PREFIX[kind]}${/^\d/.test(slug) ? `n${slug}` : slug}`;
  let name = base;
  for (let n = 2; taken.includes(name); n++) name = `${base}-${n}`;
  return name;
}

/** Whether `name` can be a label, as the shell checks it. */
export const nameOk = (name: string) => /^[\p{L}\p{N}_:.-]+$/u.test(name) && !/^\d/.test(name) && !/[.:]$/.test(name);

interface Props {
  asking: Asking | null;
  at: At | null;
  targets: RefTarget[];
  /** Sends the edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
}

/** The dialog for whatever is being asked for. */
export function InsertDialogs({ asking, at, targets, apply, onClose }: Props) {
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => setRefused(null), [asking]);
  const send = async (edit: Edit) => {
    const why = await apply(edit);
    if (why) setRefused(why);
    else onClose();
  };
  const common = { at, refused, send, onClose };
  return (
    <>
      <FootnoteDialog open={asking === 'footnote'} {...common} />
      <ReferenceDialog open={asking === 'reference'} targets={targets} {...common} />
      <LinkDialog open={asking === 'link'} {...common} />
      <NameDialog open={asking === 'name'} taken={targets.map((t) => t.name)} {...common} />
    </>
  );
}

interface DialogBits {
  open: boolean;
  at: At | null;
  refused: string | null;
  send: (edit: Edit) => Promise<void>;
  onClose: () => void;
}

function Refused({ why }: { why: string | null }) {
  return why ? (
    <p role="alert" className="text-sm text-danger">
      {why}
    </p>
  ) : null;
}

const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

function FootnoteDialog({ open, at, refused, send, onClose }: DialogBits) {
  const [text, setText] = useState('');
  useEffect(() => setText(''), [open]);
  const ready = text.trim() !== '' && at !== null;
  const go = () => ready && void send({ op: 'insertFootnote', at: at.to, text: text.trim() });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Add a footnote"
      description="It goes where the cursor was. Typst numbers footnotes on the page, so the numbers follow any change."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!ready}>
            Add footnote
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Footnote
        <textarea
          data-autofocus
          rows={3}
          value={text}
          onChange={(e) => setText(e.target.value.replace(/[\r\n]+/g, ' '))}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              go();
            }
          }}
          className={field}
        />
      </label>
      <Refused why={refused} />
    </Dialog>
  );
}

function ReferenceDialog({ open, at, targets, refused, send, onClose }: DialogBits & { targets: RefTarget[] }) {
  const [filter, setFilter] = useState('');
  const [chosen, setChosen] = useState<string | null>(null);
  useEffect(() => {
    setFilter('');
    setChosen(null);
  }, [open]);
  const shown = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return f ? targets.filter((t) => `${t.name} ${t.text} ${KIND_WORD[t.kind]}`.toLowerCase().includes(f)) : targets;
  }, [targets, filter]);
  const pick = chosen && shown.some((t) => t.name === chosen) ? chosen : (shown[0]?.name ?? null);
  const go = () => pick && at && void send({ op: 'insertReference', at: at.to, label: pick });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Add a cross-reference"
      description="Point at a named heading, figure, table or equation. The page shows its number, which follows any change."
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!pick}>
            Add cross-reference
          </Button>
        </>
      }
    >
      {targets.length === 0 ? (
        <p className="text-sm text-muted">Nothing in this file has a name yet. Put the cursor in a heading, caption or table and choose Name it, then come back.</p>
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
                  go();
                }
              }}
              className={field}
            />
          </label>
          <fieldset className="flex max-h-72 flex-col gap-0.5 overflow-y-auto">
            <legend className="sr-only">What to point at</legend>
            {shown.length === 0 && <p className="text-sm text-muted">Nothing matches.</p>}
            {shown.map((t) => (
              <label key={t.name} className={cx('flex cursor-pointer items-baseline gap-2 rounded-md px-2 py-1.5 text-sm', pick === t.name && 'bg-accent-soft')}>
                <input type="radio" name="target" checked={pick === t.name} onChange={() => setChosen(t.name)} />
                <span className="font-semibold">{KIND_WORD[t.kind]}</span>
                <span className="min-w-0 flex-1 truncate">{t.text || t.name}</span>
                <code className="text-xs text-muted">@{t.name}</code>
              </label>
            ))}
          </fieldset>
        </>
      )}
      <Refused why={refused} />
    </Dialog>
  );
}

function LinkDialog({ open, at, refused, send, onClose }: DialogBits) {
  const [url, setUrl] = useState('');
  useEffect(() => setUrl(''), [open]);
  const selected = at !== null && at.to > at.from;
  const full = /^(https?:\/\/|mailto:)/.test(url.trim()) ? url.trim() : url.includes('@') && !url.includes('/') ? `mailto:${url.trim()}` : `https://${url.trim()}`;
  const ready = selected && url.trim() !== '' && !/\s/.test(url.trim());
  const go = () => ready && void send({ op: 'makeLink', from: at.from, to: at.to, url: full });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Make a link"
      description={selected ? 'The selected words become a link to this address.' : undefined}
      actions={
        <>
          <Button onClick={onClose}>{selected ? 'Cancel' : 'Close'}</Button>
          {selected && (
            <Button variant="primary" onClick={go} disabled={!ready}>
              Make link
            </Button>
          )}
        </>
      }
    >
      {selected ? (
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Web or email address
          <input
            data-autofocus
            type="url"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                go();
              }
            }}
            className={field}
          />
        </label>
      ) : (
        <p className="text-sm">Select the words to link first, then ask again.</p>
      )}
      <Refused why={refused} />
    </Dialog>
  );
}

function NameDialog({ open, at, taken, refused, send, onClose }: DialogBits & { taken: string[] }) {
  const naming = at?.naming ?? null;
  const [name, setName] = useState('');
  useEffect(() => {
    if (open && naming) setName(suggestName(naming.kind, naming.text, taken));
    // Only a new opening suggests a name.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  const clash = taken.includes(name);
  const ready = naming !== null && at?.block != null && nameOk(name) && !clash;
  const go = () => ready && at?.block != null && void send({ op: 'addLabel', block: at.block, name });
  const what = naming ? KIND_WORD[naming.kind].toLowerCase() : 'part';
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={`Name this ${what}`}
      description={`A name lets cross-references point at this ${what}. Readers never see it.`}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!ready}>
            Save name
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Name
        <input
          data-autofocus
          value={name}
          aria-invalid={!nameOk(name) || clash}
          aria-describedby="name-help"
          onChange={(e) => setName(e.target.value.trim())}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              go();
            }
          }}
          className={field}
        />
      </label>
      <p id="name-help" className={cx('text-sm', (clash || (name !== '' && !nameOk(name))) && 'text-danger')}>
        {clash ? 'Something else already has that name.' : name !== '' && !nameOk(name) ? 'Use letters, digits and - _ : . only, not starting with a digit.' : `Cross-references will read @${name || '…'}.`}
      </p>
      <Refused why={refused} />
    </Dialog>
  );
}
