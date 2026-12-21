// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Choosing one of the workspace preset's snippets (issue #42) to paste at
// the cursor. Each is a button, so Tab and Enter reach every one.

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import type { Snippet } from '../shell/toolbar.ts';

const preview = (s: string) => (s.length > 90 ? `${s.slice(0, 87)}…` : s);

export function SnippetPicker({ open, snippets, onChoose, onClose }: { open: boolean; snippets: readonly Snippet[]; onChoose: (snippet: Snippet) => void; onClose: () => void }) {
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Paste a snippet" description="Pasted as plain words where the cursor is." actions={<Button onClick={onClose}>Cancel</Button>}>
      <ul aria-label="Snippets" className="flex flex-col gap-1">
        {snippets.map((sn, i) => (
          <li key={`${i}-${sn.name}`}>
            <button
              type="button"
              data-autofocus={i === 0 ? true : undefined}
              onClick={() => {
                onChoose(sn);
                onClose();
              }}
              className="flex w-full flex-col items-start rounded-md px-3 py-2 text-left hover:bg-sunken focus-visible:bg-sunken"
            >
              <span className="font-semibold">{sn.name}</span>
              <span className="text-sm text-muted">{preview(sn.text)}</span>
            </button>
          </li>
        ))}
      </ul>
    </Dialog>
  );
}
