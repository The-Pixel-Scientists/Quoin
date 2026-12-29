// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What an import could not bring across (issue #26), shown once over the new
// document. An import that brought everything says so in a short message
// instead.

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';

interface Props {
  imported: { from: string; notes: string[]; /** Some headings or lists were made by hand (issue #528). */ byHand?: boolean } | null;
  onClose: () => void;
  onTidy?: () => void;
}

export function ImportNotes({ imported, onClose, onTidy }: Props) {
  return (
    <Dialog
      open={imported !== null}
      onOpenChange={(o) => !o && onClose()}
      title="Imported, with some things to check"
      description={imported ? `Not everything in ${imported.from} could come across. The original is unchanged.` : undefined}
      actions={
        <>
          {imported?.byHand && (
            <Button
              onClick={() => {
                onClose();
                onTidy?.();
              }}
            >
              Tidy up…
            </Button>
          )}
          <Button variant="primary" onClick={onClose} data-autofocus>
            Show the document
          </Button>
        </>
      }
    >
      <ul className="flex max-h-[50vh] list-disc flex-col gap-2 overflow-y-auto pl-5 text-sm [overflow-wrap:anywhere]">
        {imported?.notes.map((n) => (
          <li key={n}>{n}</li>
        ))}
      </ul>
      {imported?.byHand && <p className="text-sm">Some of its headings or lists were made by hand, with bold words or typed signs. Tidy up makes real ones of them.</p>}
    </Dialog>
  );
}
