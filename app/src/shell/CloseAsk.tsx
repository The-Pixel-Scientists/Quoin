// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Asked when a window closes, Quoin quits, or another document is about
// to open in its place (#160), with writing not yet saved:
// Save, Don't save, or Cancel to keep writing.

import { useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';

export function CloseAsk({ quitting, replacing = false, files, onSave, onAnswer }: {
  /** Null when nothing is being asked; true when Quoin is quitting. */
  quitting: boolean | null;
  /** Another document is about to open in this window. */
  replacing?: boolean;
  /** The unsaved files, by name. */
  files: string[];
  /** Saves everything; true when it worked. */
  onSave: () => Promise<boolean>;
  onAnswer: (close: boolean) => void;
}) {
  const [saving, setSaving] = useState(false);
  const what = files.length === 1 ? files[0]! : `${files.length} files`;
  return (
    <Dialog
      open={quitting !== null}
      onOpenChange={(open) => {
        if (!open && !saving) onAnswer(false);
      }}
      title={`Save the changes to ${what}?`}
      description={replacing ? 'Another document is about to open in this window. Changes you don’t save are lost.' : quitting ? 'Quoin is about to quit. Changes you don’t save are lost.' : 'This window is about to close. Changes you don’t save are lost.'}
      actions={
        <>
          <Button variant="quiet" onClick={() => onAnswer(false)} aria-disabled={saving || undefined}>
            Cancel
          </Button>
          <Button onClick={() => !saving && onAnswer(true)} aria-disabled={saving || undefined}>
            Don’t save
          </Button>
          <Button
            variant="primary"
            aria-disabled={saving || undefined}
            onClick={async () => {
              if (saving) return;
              setSaving(true);
              const saved = await onSave();
              setSaving(false);
              if (saved) onAnswer(true);
            }}
          >
            {saving ? 'Saving…' : 'Save'}
          </Button>
        </>
      }
    />
  );
}
