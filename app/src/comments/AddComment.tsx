// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Writing the first message of a new comment (issue #28), on the words
// that were selected when it was asked for.

import { useEffect, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';

export function AddComment({ quote, onAdd, onClose }: { quote: string | null; onAdd: (text: string) => void; onClose: () => void }) {
  const [text, setText] = useState('');
  useEffect(() => setText(''), [quote]);
  const add = () => {
    if (!text.trim()) return;
    onAdd(text);
    onClose();
  };
  const shown = quote && quote.length > 120 ? `${quote.slice(0, 117)}…` : quote;
  return (
    <Dialog
      open={quote !== null}
      onOpenChange={(o) => !o && onClose()}
      title="Comment"
      description={shown ? `On “${shown}”. The comment is kept beside the document, not in its Typst.` : undefined}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={add} disabled={!text.trim()}>
            Add comment
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        Comment
        <textarea
          data-autofocus
          rows={4}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              add();
            }
          }}
          className="rounded-md border border-divider bg-surface px-2.5 py-2 text-sm font-normal"
        />
      </label>
    </Dialog>
  );
}
