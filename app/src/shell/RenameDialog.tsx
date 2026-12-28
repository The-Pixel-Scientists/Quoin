// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Another name for the document, which is the name of its folder (issue #465).

import { useEffect, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { onEnter } from '../ui/onEnter.ts';

/** `rename` answers with why it did not, or null. */
export function RenameDialog({ open, name, rename, onClose }: { open: boolean; name: string; rename: (name: string) => Promise<string | null>; onClose: () => void }) {
  const [next, setNext] = useState(name);
  const [refused, setRefused] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!open) return;
    setNext(name);
    setRefused(null);
  }, [open, name]);
  const go = async () => {
    const wanted = next.trim();
    if (busy) return;
    if (wanted === name) return onClose();
    setBusy(true);
    const why = await rename(wanted);
    setBusy(false);
    if (why === null) onClose();
    else setRefused(why);
  };
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Rename the document"
      description="Its folder on the computer gets the name. The title on its pages stays as you wrote it."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void go()} disabled={busy}>
            Rename
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold" onKeyDown={onEnter(() => void go())}>
        Name
        <input
          data-autofocus
          type="text"
          value={next}
          aria-invalid={refused !== null}
          onFocus={(e) => e.target.select()}
          onChange={(e) => {
            setNext(e.target.value);
            setRefused(null);
          }}
          className="rounded-md border border-divider bg-surface px-2.5 py-2 font-normal"
        />
      </label>
      <p role="alert" className="mt-2 text-sm text-danger empty:hidden">
        {refused}
      </p>
    </Dialog>
  );
}
