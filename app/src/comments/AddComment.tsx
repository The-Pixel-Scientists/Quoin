// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Writing the first message of a new comment (issue #28), on the words
// that were selected when it was asked for.

import { useEffect, useState } from 'react';

import { useStore } from '../app/store.tsx';
import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { AuthorField, useAuthor } from '../shell/AuthorField.tsx';
import { onEnter } from '../ui/onEnter.ts';

export function AddComment({ quote, known, onAdd, onClose }: { quote: string | null; /** The name versions have, where Preferences has none. */ known: string | null; /** Answers whether it was saved. What was written stays here until it is. */ onAdd: (text: string, by: string) => Promise<boolean>; onClose: () => void }) {
  const [text, setText] = useState('');
  const [saving, setSaving] = useState(false);
  const { prefs } = useStore();
  // As replies are signed, also when the name is set after git's was read.
  const author = useAuthor(prefs.author.trim() || known);
  useEffect(() => setText(''), [quote]);
  const add = async () => {
    if (!text.trim() || saving) return;
    setSaving(true);
    try {
      if (await onAdd(text, author.take())) onClose();
    } finally {
      setSaving(false);
    }
  };
  const shown = quote && quote.length > 120 ? `${quote.slice(0, 117)}…` : quote;
  return (
    <Dialog
      open={quote !== null}
      onOpenChange={(o) => !o && onClose()}
      title="Comment"
      description={shown ? `On “${shown}”. The comment is kept beside the document, not in the text.` : undefined}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void add()} disabled={!text.trim() || saving}>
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
              void add();
            }
          }}
          className="rounded-md border border-divider bg-surface px-2.5 py-2 text-sm font-normal"
        />
      </label>
      <div onKeyDown={onEnter(() => void add())}>
        <AuthorField author={author} />
      </div>
    </Dialog>
  );
}
