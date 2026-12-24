// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Help, Licences: Quoin's own licence and those of everything built into it.
// The text is long, so it scrolls in a box of its own that the keyboard can
// reach.

import { useEffect, useState } from 'react';

import { useStore } from '../app/store.tsx';
import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';

export function LicencesDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { licences } = useStore().backend;
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    if (!open || !licences) return;
    let live = true;
    licences().then(
      (t) => live && setText(t),
      (e: unknown) => live && setText(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      live = false;
    };
  }, [open, licences]);
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Licences"
      description="Quoin is free software under the GNU Affero General Public License. The fonts, the dictionaries and the other projects’ code in it keep their own licences."
      actions={
        <Button variant="primary" onClick={onClose}>
          Close
        </Button>
      }
      wide
    >
      <pre
        role="region"
        aria-label="Licence texts"
        // Nothing in it takes focus, so the box itself does, or its text could not be scrolled by key.
        tabIndex={0}
        data-autofocus
        className="h-[min(26rem,50vh)] overflow-y-auto rounded-md border border-divider bg-sunken p-3 text-xs whitespace-pre-wrap"
      >
        {text ?? 'Reading…'}
      </pre>
    </Dialog>
  );
}
