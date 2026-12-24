// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Sending a copy of the document as one file (issue #279). The person picks
// what goes along with it. Everything past what the document is made of is
// off each time this opens, so that nobody sends it by accident.

import { useEffect, useId, useState, type ReactNode } from 'react';

import type { ParcelContents, ParcelWith, Remark } from '../app/backend.ts';
import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../ui/DialogBody.tsx';

const NOTHING: ParcelWith = { comments: false, others: false, versions: false };

/** How many file names are worth reading. */
const NAMED = 6;

const several = (names: string[]) => (names.length > NAMED ? `${names.slice(0, NAMED).join(', ')} and ${names.length - NAMED} more` : names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)}` : names.join(''));

export function SendDialog({ open, contents, remarks, onClose, onChoose }: { open: boolean; contents: () => Promise<ParcelContents>; remarks: () => Promise<Remark[]>; onClose: () => void; onChoose: (chosen: ParcelWith) => void }) {
  const [chosen, setChosen] = useState(NOTHING);
  const [found, setFound] = useState<(ParcelContents & { comments: number }) | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  useEffect(() => {
    setChosen(NOTHING);
    setFound(null);
    setFailed(null);
    if (!open) return;
    let live = true;
    Promise.all([contents(), remarks().catch(() => [])]).then(
      ([c, r]) => live && setFound({ ...c, comments: r.length }),
      (e: unknown) => live && setFailed(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      live = false;
    };
  }, [open, contents, remarks]);
  const tick = (key: keyof ParcelWith, label: string, about: ReactNode) => <Tick label={label} about={about} on={chosen[key]} onChange={(on) => setChosen((c) => ({ ...c, [key]: on }))} />;
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Send a copy as one file"
      description="Makes one file to email or share. Whoever gets it opens it in Quoin and has a document of their own. Yours does not change."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => onChoose(chosen)} disabled={!found} data-autofocus>
            Choose where to save
          </Button>
        </>
      }
    >
      <DialogBody>
        <div className="flex flex-col gap-3">
          {failed !== null && (
            <p role="alert" className="text-sm">
              Quoin could not look through the document: {failed}
            </p>
          )}
          {!found && failed === null && (
            <p role="status" className="text-sm text-muted">
              Finding the files it is made of…
            </p>
          )}
          {found && (
            <>
              <p className="text-sm">
                {found.unsure
                  ? `The document has an error, so Quoin cannot tell which files it needs. All ${found.files} files in its folder go, except hidden ones.`
                  : 'The writing goes, with its pictures, data, bibliography and template.'}
              </p>
              {found.fonts.length > 0 && (
                <p className="rounded-md bg-sunken px-3 py-2 text-sm">
                  {several(found.fonts)} {found.fonts.length === 1 ? 'is a font' : 'are fonts'} on your computer and will not go. Without {found.fonts.length === 1 ? 'it' : 'them'}, the pages will look different on theirs.
                </p>
              )}
              {found.packages.length > 0 && (
                <p className="rounded-md bg-sunken px-3 py-2 text-sm">
                  {several(found.packages)} {found.packages.length === 1 ? 'is a package' : 'are packages'} on your computer and will not go. Without {found.packages.length === 1 ? 'it' : 'them'}, the pages cannot be drawn on theirs.
                </p>
              )}
              {found.comments > 0 && tick('comments', found.comments === 1 ? 'With the comment' : `With the ${found.comments} comments`, 'Names, dates and answers go too.')}
              {found.others.length > 0 && tick('others', found.others.length === 1 ? 'With the other file in its folder' : `With the ${found.others.length} other files in its folder`, `The document does not use ${several(found.others)}.`)}
              {found.versions && tick('versions', 'With its versions', 'They hold everything ever taken out of the document, any files kept with it, and the name and email address of whoever saved each one.')}
            </>
          )}
        </div>
      </DialogBody>
    </Dialog>
  );
}

function Tick({ label, about, on, onChange }: { label: string; about: ReactNode; on: boolean; onChange: (on: boolean) => void }) {
  const id = useId();
  return (
    <div className="flex items-start gap-2.5 text-sm">
      <input id={id} type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} aria-describedby={`${id}-about`} className="mt-0.5 size-4 accent-(--color-accent)" />
      <span className="min-w-0">
        <label htmlFor={id} className="font-semibold">
          {label}
        </label>
        <span id={`${id}-about`} className="block break-words text-muted">
          {about}
        </span>
      </span>
    </div>
  );
}
