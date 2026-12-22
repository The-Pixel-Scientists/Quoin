// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Opening a document from the address it is published at (issue #154). The
// copy is made first, with this dialog still open, so a wrong address or
// token can be put right without starting again. Only then does the window
// leave the document it has open.

import { useEffect, useId, useRef, useState } from 'react';

import { useStore } from '../app/store.tsx';
import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { DialogBody } from '../ui/DialogBody.tsx';
import { TokenField } from './PublishSection.tsx';
import { isWeb, nameFrom } from './publishing.ts';

export function OpenPublished({ open, onClose, pickFolder }: { open: boolean; onClose: () => void; pickFolder: (name: string) => Promise<string | null> }) {
  const { backend, openPath, say } = useStore();
  const [address, setAddress] = useState('');
  const [token, setToken] = useState('');
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState('');
  const [form, help] = [useId(), useId()];
  const waited = useRef(open);
  waited.current = open;
  useEffect(() => {
    if (open) return;
    // A token never waits in the window for the next time.
    setAddress('');
    setToken('');
    setProblem('');
  }, [open]);

  const start = async () => {
    setProblem('');
    try {
      const folder = await pickFolder(nameFrom(address));
      if (!folder) return;
      setBusy(true);
      const place = await backend.publishing!.copy(address, isWeb(address) ? token : '', folder);
      const watched = waited.current;
      onClose();
      const session = place === 'memory' ? ' This computer has no keychain that Quoin can use, so it will ask for the token again next time it starts.' : '';
      say(`The document is now in ${folder}, with all its versions.${session}`, 'success');
      // Whoever went back to their writing meanwhile is left there.
      if (watched) await openPath(folder);
    } catch (e) {
      const why = e instanceof Error ? e.message : String(e);
      if (waited.current) setProblem(why);
      else say(`The published document could not be copied: ${why}`, 'danger');
    } finally {
      setBusy(false);
    }
  };

  const field = 'min-h-control w-full rounded-md border border-divider bg-surface px-2.5 text-sm font-normal';
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Open a published document"
      description="Makes a copy on this computer, with all its versions. Publishing from the copy sends your changes back to the same address."
      actions={
        <>
          {/* Closing does not stop the copy, so it is not called Cancel then. */}
          <Button onClick={onClose}>
            {busy ? 'Close' : 'Cancel'}
          </Button>
          <Button type="submit" form={form} variant="primary" disabled={busy || !address.trim()}>
            Choose where to keep it
          </Button>
        </>
      }
    >
      <DialogBody>
        <form
          id={form}
          className="flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault();
            void start();
          }}
        >
          <div className="flex flex-col gap-1.5">
            <label className="flex flex-col gap-1.5 text-sm font-semibold">
              Address
              <input value={address} autoComplete="off" spellCheck={false} autoCapitalize="none" readOnly={busy} data-autofocus aria-describedby={help} onChange={(e) => (setAddress(e.target.value), setProblem(''))} className={field} />
            </label>
            <p id={help} className="text-xs text-muted">
              The address it was published to: a repository on a git website, or a shared folder.
            </p>
          </div>
          {isWeb(address) && <TokenField value={token} onChange={setToken} again={false} opening />}
          {problem && (
            <p role="alert" className="text-sm break-words text-danger">
              {problem}
            </p>
          )}
          <p role="status" className="text-sm text-muted">
            {busy ? 'Copying the document. A long one can take a few minutes. You can close this and write on: Quoin says when it is done.' : ''}
          </p>
        </form>
      </DialogBody>
    </Dialog>
  );
}
