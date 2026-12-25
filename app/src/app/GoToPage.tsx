// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Asks which page to go to (issue #386).

import { useEffect, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { onEnter } from '../ui/onEnter.ts';

export function GoToPage({ open, pages, now, go, onClose }: { open: boolean; pages: number; /** The page the cursor is on, from 1. */ now: number; go: (page: number) => void; onClose: () => void }) {
  const [page, setPage] = useState('');
  const [wrong, setWrong] = useState(false);
  useEffect(() => {
    setPage('');
    setWrong(false);
  }, [open]);
  const choose = () => {
    const n = Number(page || now);
    if (!Number.isInteger(n) || n < 1 || n > pages) return setWrong(true);
    onClose();
    go(n);
  };
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Go to a page"
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={choose}>
            Go
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold" onKeyDown={onEnter(choose)}>
        Page, from 1 to {pages}
        <input
          data-autofocus
          type="text"
          inputMode="numeric"
          value={page}
          placeholder={String(now)}
          aria-invalid={wrong}
          onChange={(e) => {
            setPage(e.target.value);
            setWrong(false);
          }}
          className="w-28 rounded-md border border-divider bg-surface px-2.5 py-2 font-normal"
        />
      </label>
      <p role="alert" className="mt-2 text-sm text-danger empty:hidden">
        {wrong && `There are pages 1 to ${pages}.`}
      </p>
    </Dialog>
  );
}
