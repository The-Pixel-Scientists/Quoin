// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Asked when a document is opened that Quoin stopped in the middle of, with
// writing not yet saved (#165). Closing the dialog decides nothing: the copy
// stays, and is offered again next time.

import { fileNames, useStore } from '../app/store.tsx';
import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { when } from '../versions/versions.ts';

export function BringBack() {
  const { left, answerLeft, doc, chapters, prefs } = useStore();
  const nameOf = doc && prefs.mode !== 'expert' ? fileNames(doc, chapters) : (f: string) => f;
  const names = (left?.files ?? []).map((f) => nameOf(f.file));
  const changed = (left?.files ?? []).filter((f) => f.changed).map((f) => nameOf(f.file));
  const listed = (all: string[]) => (all.length > 3 ? `${all.length} files` : new Intl.ListFormat('en-GB').format(all));
  return (
    <Dialog
      open={left !== null}
      onOpenChange={(open) => !open && answerLeft('later')}
      title="Bring back your unsaved writing?"
      description={left ? `Quoin stopped before ${listed(names)} could be saved. It has a copy from ${when(left.at)}. Bringing it back changes nothing on disk until you save.` : undefined}
      actions={
        <>
          <Button onClick={() => answerLeft('drop')}>Delete the copy</Button>
          {/* A copy older than the saved version is most likely not wanted, and Enter must not put it in its place. */}
          {changed.length > 0 && (
            <Button data-autofocus onClick={() => answerLeft('later')}>
              Not now
            </Button>
          )}
          <Button variant={changed.length > 0 ? undefined : 'primary'} data-autofocus={changed.length === 0 || undefined} onClick={() => answerLeft('back')}>
            Bring it back
          </Button>
        </>
      }
    >
      {changed.length > 0 && (
        <p className="text-sm">
          The saved version of {listed(changed)} has changed since then. If you bring your writing back, saving it will replace that version.
        </p>
      )}
    </Dialog>
  );
}
