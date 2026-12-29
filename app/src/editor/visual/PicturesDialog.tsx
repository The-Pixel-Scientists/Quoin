// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Several pictures that go in at once (issue #514), once their files are in
// the document's folder: what each shows, and how many stand in a row.

import { useEffect, useRef, useState } from 'react';

import type { Backend } from '../../app/backend.ts';
import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../../ui/DialogBody.tsx';
import type { Edit } from './model.ts';
import { kindOf } from './pictures.ts';

/** The most that go in at once, as the shell has it. */
export const MOST_PICTURES = 60;
const ACROSS = [1, 2, 3, 4] as const;

const nameOf = (path: string) => path.split('/').pop()!;

/** The pictures at `paths`, small, as they are read one after another. */
function useThumbnails(paths: readonly string[] | null, file: string | null, picture: Backend['picture']) {
  const [shown, setShown] = useState<ReadonlyMap<string, string>>(new Map());
  useEffect(() => {
    if (!paths || !file || !picture) return;
    let live = true;
    const made = new Map<string, string>();
    void (async () => {
      for (const path of paths) {
        const kind = kindOf(path);
        // A PDF is not drawn here, and one that can't be read keeps its name.
        const bytes = kind && (await picture(file, `/${path}`).catch(() => null));
        if (!live) return;
        if (!bytes) continue;
        made.set(path, URL.createObjectURL(new Blob([bytes], { type: kind })));
        setShown(new Map(made));
      }
    })();
    return () => {
      live = false;
      made.forEach((url) => URL.revokeObjectURL(url));
      setShown(new Map());
    };
  }, [paths, file, picture]);
  return shown;
}

interface Props {
  /** Where they are in the document's folder, or null when there are none to add. */
  paths: readonly string[] | null;
  /** Where the cursor was, in source bytes. */
  at: number | null;
  file: string | null;
  backend: Backend;
  refused: string | null;
  send: (edit: Edit) => Promise<unknown>;
  onClose: () => void;
}

export function PicturesDialog({ paths, at, file, backend, refused, send, onClose }: Props) {
  const [alts, setAlts] = useState<readonly string[]>([]);
  const [across, setAcross] = useState<number>(2);
  /** Kept while the window closes. */
  const [held, setHeld] = useState<readonly string[]>([]);
  const boxes = useRef<(HTMLInputElement | null)[]>([]);
  const thumbnails = useThumbnails(paths, file, backend.picture);
  useEffect(() => {
    if (!paths) return;
    setHeld(paths);
    setAlts(paths.map(() => ''));
    setAcross(paths.length > 4 ? 3 : 2);
  }, [paths]);
  const go = () => {
    if (at === null || !paths) return;
    void send({ op: 'insertPictures', at, pictures: paths.map((path, i) => ({ path, alt: (alts[i] ?? '').trim() })), across });
  };
  const silent = alts.filter((a) => !a.trim()).length;
  return (
    <Dialog
      open={paths !== null}
      onOpenChange={(o) => !o && onClose()}
      title={`Add ${held.length} pictures`}
      description="Say what each one shows, for people who cannot see it. A screen reader reads that out."
      wide
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={at === null}>
            Add pictures
          </Button>
        </>
      }
    >
      <DialogBody>
        <ol className="flex flex-col gap-3">
          {held.map((path, i) => (
            <li key={path} className="flex items-center gap-3">
              <span className="grid size-16 shrink-0 place-items-center overflow-hidden rounded-md border border-divider bg-surface">{thumbnails.get(path) && <img src={thumbnails.get(path)} alt="" draggable={false} className="max-h-full max-w-full object-contain" />}</span>
              <label className="flex min-w-0 flex-1 flex-col gap-1 text-sm">
                <span className="truncate text-muted">{nameOf(path)}</span>
                <input
                  ref={(e) => {
                    boxes.current[i] = e;
                  }}
                  {...(i === 0 ? { 'data-autofocus': true } : {})}
                  value={alts[i] ?? ''}
                  placeholder="What it shows"
                  onChange={(e) => setAlts(alts.map((a, n) => (n === i ? e.target.value : a)))}
                  onKeyDown={(e) => {
                    if (e.key !== 'Enter') return;
                    e.preventDefault();
                    // On to the next, and from the last one into the writing.
                    if (i + 1 < held.length && !e.ctrlKey && !e.metaKey) boxes.current[i + 1]?.focus();
                    else go();
                  }}
                  className="min-h-control w-full rounded-md border border-divider bg-surface px-2.5 font-normal"
                />
              </label>
            </li>
          ))}
        </ol>
      </DialogBody>
      <p className={`text-sm text-muted ${silent === 0 ? 'invisible' : ''}`}>{silent === 1 ? 'One of them has no words, and is' : `${silent} of them have no words, and are`} silent to a screen reader. They can be added later.</p>
      <fieldset className="flex flex-wrap items-center gap-x-5 text-sm">
        <legend className="font-semibold">Pictures in a row</legend>
        {ACROSS.map((n) => (
          <label key={n} className="flex min-h-control items-center gap-2">
            <input type="radio" name="q-pictures-across" checked={across === n} onChange={() => setAcross(n)} className="size-4 accent-(--color-accent)" />
            {n}
          </label>
        ))}
      </fieldset>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
