// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What a new document starts from (issue #42): the starters that ship with
// Quoin and the person's own templates, which are documents they kept with
// Save as template. The shell keeps the files; the page names them by id.

import { useCallback, useEffect, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import type { Backend, Starter } from '../app/backend.ts';

/** The starters the shell offers, read again whenever `refresh` is called. Empty without a shell. */
export function useStarters(backend: Backend) {
  const [starters, setStarters] = useState<Starter[]>([]);
  const refresh = useCallback(() => {
    if (!backend.starters) return;
    backend.starters().then(setStarters, () => setStarters([]));
  }, [backend]);
  useEffect(refresh, [refresh]);
  return { starters, refresh };
}

/** Which starter New document uses: the preset's, then the person's own choice, if the shell still has it. */
export function starterFor(starters: Starter[], preset: string | undefined, usual: string): string {
  const known = (id: string | undefined) => !!id && (starters.length === 0 || starters.some((s) => s.id === id));
  if (known(preset)) return preset!;
  if (known(usual)) return usual;
  return 'plain';
}

export function StarterDialog({
  open,
  starters,
  initial,
  onClose,
  onChoose,
  onRemove,
}: {
  open: boolean;
  starters: Starter[];
  /** The one picked when the dialog opens. */
  initial: string;
  onClose: () => void;
  onChoose: (id: string) => void;
  onRemove?: (starter: Starter) => void;
}) {
  const [id, setId] = useState(initial);
  useEffect(() => {
    if (open) setId(starters.some((s) => s.id === initial) ? initial : (starters[0]?.id ?? 'plain'));
  }, [open, initial, starters]);
  const shipped = starters.filter((s) => !s.own);
  const own = starters.filter((s) => s.own);
  const row = (s: Starter) => (
    <div key={s.id} className="flex items-start gap-2 rounded-md px-2 py-1.5 hover:bg-sunken">
      <label className="flex flex-1 cursor-pointer items-start gap-2.5">
        <input type="radio" name="starter" className="mt-1" checked={id === s.id} onChange={() => setId(s.id)} data-autofocus={id === s.id ? true : undefined} />
        <span className="flex flex-col">
          <span className="font-semibold">{s.name}</span>
          {s.description && <span className="text-sm text-muted">{s.description}</span>}
        </span>
      </label>
      {s.own && onRemove && (
        <Button variant="quiet" onClick={() => onRemove(s)} aria-label={`Remove the template ${s.name}`}>
          Remove
        </Button>
      )}
    </div>
  );
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="New document from a template"
      description="Choose what it starts with. You pick where it goes next."
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => onChoose(id)} disabled={!starters.length}>
            Choose where to make it
          </Button>
        </>
      }
    >
      <fieldset className="flex flex-col gap-1">
        <legend className="mb-1 text-sm font-semibold text-muted">Starters</legend>
        {shipped.map(row)}
      </fieldset>
      <fieldset className="mt-3 flex flex-col gap-1">
        <legend className="mb-1 text-sm font-semibold text-muted">Your templates</legend>
        {own.length ? own.map(row) : <p className="px-2 text-sm text-muted">None yet. Open a document you want to reuse and choose Save as template.</p>}
      </fieldset>
    </Dialog>
  );
}

export function SaveTemplateDialog({
  open,
  starters,
  slots = false,
  onClose,
  onSave,
}: {
  open: boolean;
  starters: Starter[];
  /** The document has a template with slots, so its writing can be left out. */
  slots?: boolean;
  onClose: () => void;
  /** Resolves when kept; rejects with why. */
  onSave: (name: string, description: string, replace: boolean, blank: boolean) => Promise<void>;
}) {
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [blank, setBlank] = useState(true);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (open) {
      setName('');
      setDescription('');
      setBlank(true);
      setError('');
    }
  }, [open]);
  const clash = starters.find((s) => s.own && s.name.trim().toLowerCase() === name.trim().toLowerCase());
  const shippedClash = starters.some((s) => !s.own && s.name.toLowerCase() === name.trim().toLowerCase());
  const save = () => {
    if (!name.trim()) return setError('Give the template a name.');
    setBusy(true);
    onSave(name.trim(), description.trim(), !!clash, slots && blank).then(
      () => setBusy(false),
      (e: unknown) => {
        setBusy(false);
        setError(e instanceof Error ? e.message : String(e));
      },
    );
  };
  const field = 'min-h-control rounded-md border border-divider bg-surface px-2.5 text-sm font-normal';
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Save as template"
      description="Saves this document, then keeps a copy of its files for new documents to start from. Comments stay behind."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={save} disabled={busy}>
            {clash ? 'Replace template' : 'Save template'}
          </Button>
        </>
      }
    >
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          save();
        }}
        // Two text fields and no submit button inside, so Enter would not submit on its own.
        onKeyDown={(e) => {
          if (e.key === 'Enter' && e.target instanceof HTMLInputElement) {
            e.preventDefault();
            save();
          }
        }}
      >
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Name
          <input value={name} maxLength={80} onChange={(e) => (setName(e.target.value), setError(''))} className={field} data-autofocus />
        </label>
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          <span>
            What it is for <span className="font-normal text-muted">(optional)</span>
          </span>
          <input value={description} maxLength={200} onChange={(e) => setDescription(e.target.value)} className={field} />
        </label>
        {slots && (
          <label className="flex items-start gap-2 text-sm">
            <input type="checkbox" checked={blank} onChange={(e) => setBlank(e.target.checked)} className="mt-0.5 size-4 accent-(--color-accent)" />
            <span>
              Leave the writing and pictures out
              <span className="block text-muted">New documents start with the look and empty slots.</span>
            </span>
          </label>
        )}
        {clash && <p className="text-sm text-muted">You already have a template called {clash.name}. Saving replaces it.</p>}
        {shippedClash && !clash && <p className="text-sm text-muted">Quoin has a starter of that name too; yours is listed under Your templates.</p>}
        {error && (
          <p role="alert" className="text-sm text-danger">
            {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}
