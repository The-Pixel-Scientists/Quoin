// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Asked when a save could not be done: the file was changed by someone else,
// the document's folder has gone, or the disk would not take it. Closing the
// dialog leaves the writing in the window, unsaved.

import type { ReactNode } from 'react';

import { besideName } from '../app/notSaved.ts';
import type { Trouble } from '../app/notSaved.ts';
import { fileNames, useStore } from '../app/store.tsx';
import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { pickFolder, pickNewFolder } from './desktop.ts';

export function NotSavedAsk() {
  const { stopped, answerStopped, doc, chapters, prefs, say } = useStore();
  const failed = (e: unknown) => say(e instanceof Error ? e.message : String(e), 'danger');
  const elsewhere = () =>
    void pickNewFolder('Save the document in a new place', `${doc?.name ?? 'Untitled'} copy`).then((path) => path && answerStopped({ do: 'elsewhere', path }), failed);
  const cancel = (
    <Button variant="quiet" onClick={() => answerStopped({ do: 'cancel' })}>
      Cancel
    </Button>
  );
  const again = (main: boolean) => (
    <Button {...(main ? { variant: 'primary', 'data-autofocus': true } : {})} onClick={() => answerStopped({ do: 'again' })}>
      Try again
    </Button>
  );
  const file = stopped?.file ?? '';
  const beside = besideName(file, doc?.files ?? []);
  // As the list of files will have it.
  const nameBeside = doc && prefs.mode !== 'expert' ? fileNames({ ...doc, files: [...doc.files, beside] }, chapters)(beside) : beside;
  const words: Record<Trouble, { title: string; description: string; actions: ReactNode }> = {
    changed: {
      title: `${file} was changed outside Quoin`,
      description: `Another program, another window or a shared folder has saved a different version of it since you opened it. Keep both, and the other version is put beside yours as “${nameBeside}”.`,
      actions: (
        <>
          {cancel}
          <Button onClick={() => answerStopped({ do: 'replace' })}>Replace it</Button>
          <Button variant="primary" data-autofocus onClick={() => answerStopped({ do: 'both' })}>
            Keep both
          </Button>
        </>
      ),
    },
    gone: {
      title: 'The document’s folder is not there',
      description: `Quoin cannot find ${doc?.root ?? 'it'}. It may have been moved or renamed, or be on a drive that is not connected. Your writing is still in this window.`,
      actions: (
        <>
          {cancel}
          {again(false)}
          <Button onClick={elsewhere}>Save elsewhere</Button>
          <Button variant="primary" data-autofocus onClick={() => void pickFolder().then((path) => path && answerStopped({ do: 'found', path }), failed)}>
            Find it
          </Button>
        </>
      ),
    },
    disk: {
      title: `${file} could not be saved`,
      description: `The save stopped because ${stopped?.why ?? ''}. Your writing is still in this window.`,
      actions: (
        <>
          {cancel}
          <Button onClick={elsewhere}>Save elsewhere</Button>
          {again(true)}
        </>
      ),
    },
  };
  const { title, description, actions } = words[stopped?.trouble ?? 'disk'];
  return <Dialog open={stopped !== null} onOpenChange={(open) => !open && answerStopped({ do: 'cancel' })} title={title} description={description} actions={actions} />;
}
