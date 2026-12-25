// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A document dropped on the window becomes a new one, so this asks first
// (issue #187).

import { isParcel } from '../app/drops.ts';
import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';

export function ImportDropped({ name, onImport, onClose }: { name: string | null; onImport: () => void; onClose: () => void }) {
  // Pictures are found from where the file is, which a drop does not say.
  const beside = name !== null && /\.(md|markdown|qmd|rmd|tex)$/i.test(name);
  const parcel = name !== null && isParcel(name);
  return (
    <Dialog
      open={name !== null}
      onOpenChange={(o) => !o && onClose()}
      title={`${parcel ? 'Open' : 'Import'} ${name ?? ''}?`}
      description={parcel ? 'You get a copy of your own, in a folder you choose. The file is not changed.' : 'It becomes a new Quoin document, in a folder you choose. The original is not changed.'}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={onImport} data-autofocus>
            Choose a folder
          </Button>
        </>
      }
    >
      {beside && <p className="text-sm">If it uses pictures or other files kept beside it, choose Import in the File menu instead. A dropped file comes without them.</p>}
    </Dialog>
  );
}
