// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The other version of a file that "Keep both" left beside it (issue #266):
// what it is, what differs from the person's own, and a way to remove it.

import { useState } from 'react';

import { otherOf } from '../app/notSaved.ts';
import { fileNames, useStore } from '../app/store.tsx';
import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { Notice } from '../fairfold/layout/Notice.tsx';
import { CompareView } from '../versions/CompareView.tsx';

/** Above the writing, while the file on screen is another version of one. */
export function KeptNotice() {
  const { backend, doc, chapters, file, openFile, removeKept, setDiffering } = useStore();
  const [asking, setAsking] = useState(false);
  const other = file ? otherOf(file) : null;
  if (!doc || !file || file === doc.main || !other || !doc.files.includes(other.of)) return null;
  const nameOf = fileNames(doc, chapters);
  return (
    <>
      <Notice
        tone="info"
        className="mx-7 mt-3"
        title={`This is the other version of ${nameOf(other.of)}`}
        action={
          <span className="flex flex-wrap gap-2">
            {backend.comparing?.compareKept && <Button onClick={() => setDiffering(file)}>See what differs</Button>}
            <Button onClick={() => void openFile(other.of)}>Go to yours</Button>
            {backend.removeKept && <Button onClick={() => setAsking(true)}>Remove it</Button>}
          </span>
        }
      >
        Quoin kept it when both had changed. It is not printed with the document. Copy anything you want from it into yours, then remove it.
      </Notice>
      <Dialog
        open={asking}
        onOpenChange={setAsking}
        title={`Remove ${nameOf(file)}?`}
        description="The file is deleted from the document’s folder, and Undo does not bring it back. Your own version stays as it is."
        actions={
          <>
            <Button variant="quiet" data-autofocus onClick={() => setAsking(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                setAsking(false);
                void removeKept(file, other.of);
              }}
            >
              Remove it
            </Button>
          </>
        }
      />
    </>
  );
}

/** What differs, over the window, when the notice or the message after a save asks for it. */
export function KeptDifference() {
  const { doc, chapters, differing, setDiffering } = useStore();
  const other = differing ? otherOf(differing) : null;
  if (!doc || !differing || !other) return null;
  return <CompareView kept={{ file: differing, of: other.of, name: fileNames(doc, chapters)(differing) }} onClose={() => setDiffering(null)} />;
}
