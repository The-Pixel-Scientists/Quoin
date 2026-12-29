// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What a new document starts from (issue #42): the starters that ship with
// Quoin and the person's own templates, which are documents they kept with
// Save as template. The shell keeps the files; the page names them by id.
// Each is shown by a picture of its first page (issue #33).

import { useCallback, useEffect, useRef, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../ui/DialogBody.tsx';
import { onEnter } from '../ui/onEnter.ts';
import type { Backend, MadeTemplate, Starter } from '../app/backend.ts';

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

/** What people may call the shipped ones, for Find anything. */
export const STARTER_WORDS: Record<string, string> = {
  agreement: 'contract terms clauses legal hire lease licence memorandum understanding',
  article: 'paper journal academic',
  briefing: 'brief policy memo',
  certificate: 'award diploma attendance prize',
  cv: 'cv résumé resume curriculum vitae job application',
  invoice: 'bill quote quotation estimate receipt payment',
  leaflet: 'flyer brochure pamphlet trifold tri-fold fold in three',
  letter: 'formal correspondence',
  minutes: 'meeting agenda attendees apologies actions',
  newsletter: 'news bulletin magazine',
  play: 'script drama theatre theater stage screenplay film scene act dialogue character speech',
  poster: 'notice conference a1',
  report: 'project business annual',
  thesis: 'dissertation phd masters',
};

/** Which starter New document uses: the preset's, then the person's own choice, if the shell still has it. */
export function starterFor(starters: Starter[], preset: string | undefined, usual: string): string {
  const known = (id: string | undefined) => !!id && (starters.length === 0 || starters.some((s) => s.id === id));
  if (known(preset)) return preset!;
  if (known(usual)) return usual;
  return 'plain';
}

/**
 * A picture of each starter's first page, drawn one at a time while the
 * gallery is open. Shipped ones never change, so they are drawn once; the
 * person's own are drawn again each time it opens.
 */
function usePictures(open: boolean, starters: Starter[], picture: Backend['starterPicture']) {
  const [pictures, setPictures] = useState<Record<string, string>>({});
  const drawn = useRef(new Set<string>());
  useEffect(() => {
    if (!open || !picture) return;
    let live = true;
    void (async () => {
      for (const s of starters) {
        if (!live) return;
        if (!s.own && drawn.current.has(s.id)) continue;
        // One that cannot be drawn still has its name and description.
        const svg = await picture(s.id).catch(() => null);
        if (svg === null) continue;
        drawn.current.add(s.id);
        setPictures((all) => ({ ...all, [s.id]: `data:image/svg+xml,${encodeURIComponent(svg)}` }));
      }
    })();
    return () => {
      live = false;
    };
  }, [open, starters, picture]);
  return pictures;
}

export function StarterDialog({
  open,
  starters,
  picture,
  initial,
  onClose,
  onChoose,
  onRemove,
  onFromWord,
  onChange,
}: {
  open: boolean;
  starters: Starter[];
  picture?: Backend['starterPicture'];
  /** The one picked when the dialog opens. */
  initial: string;
  onClose: () => void;
  onChoose: (id: string) => void;
  onRemove?: (starter: Starter) => void;
  /** Asks for a Word file and makes a template of it; null when the person cancels. */
  onFromWord?: (() => Promise<MadeTemplate | null>) | undefined;
  /** Given, the choice is for the open document, not a new one. Rejects with why it cannot be. */
  onChange?: ((id: string) => Promise<void>) | undefined;
}) {
  const [changing, setChanging] = useState(false);
  const change = () => {
    if (changing) return;
    setChanging(true);
    setMade(null);
    setFailed('');
    onChange!(id)
      .catch((e: unknown) => setFailed(e instanceof Error ? e.message : String(e)))
      .finally(() => setChanging(false));
  };
  const [id, setId] = useState(initial);
  const [making, setMaking] = useState(false);
  const [made, setMade] = useState<MadeTemplate | null>(null);
  const [failed, setFailed] = useState('');
  /** One just made, to be picked once it is listed. */
  const wanted = made?.id ?? initial;
  useEffect(() => {
    if (open) setId(starters.some((s) => s.id === wanted) ? wanted : (starters[0]?.id ?? 'plain'));
  }, [open, wanted, starters]);
  useEffect(() => {
    if (!open) return;
    setMade(null);
    setFailed('');
  }, [open]);
  // The list above may have grown and pushed what there is to say out of sight.
  const saying = useRef<HTMLDivElement>(null);
  const sorry = useRef<HTMLParagraphElement>(null);
  useEffect(() => {
    if (made) saying.current?.scrollIntoView?.({ block: 'nearest' });
    if (failed) sorry.current?.scrollIntoView?.({ block: 'nearest' });
  }, [made, failed, starters]);
  const fromWord = () => {
    if (making) return;
    setMaking(true);
    setMade(null);
    setFailed('');
    onFromWord!()
      .then(setMade, (e: unknown) => setFailed(e instanceof Error ? e.message : String(e)))
      .finally(() => setMaking(false));
  };
  const shipped = starters.filter((s) => !s.own);
  const own = starters.filter((s) => s.own);
  const pictures = usePictures(open, starters, picture);
  const card = (s: Starter) => (
    <div key={s.id} className="flex flex-col items-start gap-1">
      <label
        className={cx(
          'flex w-full flex-1 cursor-pointer flex-col gap-2 rounded-md border p-2 hover:bg-sunken has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-focus',
          id === s.id ? 'border-accent bg-accent-soft' : 'border-divider',
        )}
      >
        {picture && (
          // Paper is white in the dark scheme too, and may be on its side. The name says what it is.
          <span className="flex aspect-[210/297] w-full items-center justify-center overflow-hidden rounded-sm bg-sunken">{pictures[s.id] && <img src={pictures[s.id]} alt="" className="max-h-full max-w-full rounded-sm border border-divider bg-[#fff]" />}</span>
        )}
        <span className="flex items-start gap-2">
          <input type="radio" name="starter" className="mt-1 shrink-0 focus-visible:outline-none" checked={id === s.id} onChange={() => setId(s.id)} data-autofocus={id === s.id ? true : undefined} />
          <span className="flex min-w-0 flex-col">
            <span className="font-semibold wrap-break-word">{s.name}</span>
            {s.description && <span className="text-xs text-muted">{s.description}</span>}
          </span>
        </span>
      </label>
      {s.own && onRemove && (
        <Button variant="quiet" onClick={() => onRemove(s)} aria-label={`Remove the template ${s.name}`}>
          Remove
        </Button>
      )}
    </div>
  );
  const cards = 'grid grid-cols-2 gap-3 sm:grid-cols-4';
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={onChange ? 'Change the template' : 'New document from a template'}
      description={onChange ? 'Your words and pictures stay, and move to where the template you choose has a place for them. You can put it back afterwards.' : 'Choose what it starts with. You pick where it goes next.'}
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          {onChange ? (
            <Button variant="primary" onClick={change} disabled={!starters.length} aria-disabled={changing || undefined}>
              {changing ? 'Changing…' : 'Use this template'}
            </Button>
          ) : (
            <Button variant="primary" onClick={() => onChoose(id)} disabled={!starters.length}>
              Choose where to make it
            </Button>
          )}
        </>
      }
    >
      <DialogBody onKeyDown={onEnter(() => starters.length > 0 && (onChange ? change() : onChoose(id)))}>
        <fieldset>
          <legend className="mb-2 text-sm font-semibold text-muted">{onChange ? 'With Quoin' : 'Starters'}</legend>
          <div className={cards}>{shipped.map(card)}</div>
        </fieldset>
        <fieldset className="mt-4">
          <legend className="mb-2 text-sm font-semibold text-muted">Your templates</legend>
          {own.length ? <div className={cards}>{own.map(card)}</div> : <p className="text-sm text-muted">None yet. Open a document you want to reuse and choose Save as template.</p>}
          {onFromWord && (
            <div ref={saying} className="mt-3 flex flex-col items-start gap-1.5">
              <Button onClick={fromWord} aria-disabled={making || undefined}>
                {making ? 'Reading the Word file…' : 'Make one from a Word file…'}
              </Button>
              <p className="text-xs text-muted">Takes the logo, fonts, colours, header and footer from your organisation’s letterhead or report. The file stays as it is.</p>
              <div role="status" className="text-sm">
                {made && (
                  <>
                    <p className="font-semibold">{made.name} is with your templates.</p>
                    {made.notes.length > 0 && (
                      <ul className="mt-1 flex list-disc flex-col gap-1 pl-5 [overflow-wrap:anywhere]">
                        {made.notes.map((n) => (
                          <li key={n}>{n}</li>
                        ))}
                      </ul>
                    )}
                  </>
                )}
              </div>
            </div>
          )}
          {failed && (
            <p ref={sorry} role="alert" className="mt-1.5 text-sm text-danger">
              {failed}
            </p>
          )}
        </fieldset>
      </DialogBody>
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
