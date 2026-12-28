// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Printing a document that has a copy for each row of a list, such as a
// certificate for each person (issue #476): the copy on the pages, or all.

import { useEffect, useRef, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import type { Copies } from './backend.ts';

/** The most copies the print dialog is given at once. More go in a PDF, which a printer takes page by page. */
export const MOST_COPIES = 200;

interface Props {
  /** What the copies are for, or null while nothing is asked. */
  copies: Copies | null;
  onThis: () => void;
  /** Prints them all. `drawn` hears how many are ready, and answers whether to go on. */
  onAll: (drawn: (ready: number) => boolean) => Promise<void>;
  /** Makes one PDF of them all. */
  onPdf: () => void;
  onClose: () => void;
}

export function PrintCopiesDialog({ copies, onThis, onAll, onPdf, onClose }: Props) {
  const [ready, setReady] = useState<number | null>(null);
  const stopped = useRef(false);
  useEffect(() => {
    stopped.current = false;
    setReady(null);
  }, [copies]);
  // It keeps its words while it closes.
  const last = useRef(copies);
  last.current = copies ?? last.current;
  const count = last.current?.count ?? 0;
  const many = count > MOST_COPIES;
  const all = async () => {
    setReady(0);
    await onAll((n) => {
      if (!stopped.current) setReady(n);
      return !stopped.current;
    });
  };
  const close = () => {
    stopped.current = true;
    onClose();
  };
  return (
    <Dialog
      open={copies !== null}
      onOpenChange={(o) => !o && close()}
      title="Which copies to print"
      description={`The document has a copy for each of the ${count} rows in ${last.current?.file ?? ''}. The pages show the one for row ${last.current?.shown ?? 1}.${many ? ' That is too many to send to a printer from here, but one PDF can hold them all.' : ''}`}
      actions={
        ready !== null ? (
          <Button onClick={close}>Cancel</Button>
        ) : (
          <>
            <Button onClick={close}>Cancel</Button>
            <Button onClick={onThis}>Only this one</Button>
            <Button data-autofocus variant="primary" onClick={many ? onPdf : () => void all()}>
              {many ? 'Make one PDF' : `All ${count}`}
            </Button>
          </>
        )
      }
    >
      <p role="status" className="text-sm empty:hidden">
        {ready !== null && `${ready} of ${count} ready to print.`}
      </p>
    </Dialog>
  );
}
