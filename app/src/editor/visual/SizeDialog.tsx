// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How large the selected words are (issue #475).

import { useEffect, useId, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { onEnter } from '../../ui/onEnter.ts';
import type { At } from './InsertTools.tsx';
import type { Edit } from './model.ts';
import { SIZES, shareOf } from './sizes.ts';

interface Props {
  open: boolean;
  /** The selected words, in source bytes. */
  at: At | null;
  /** The size they all have now, such as `1.5em`, or `mixed` when they differ. */
  now: string | null;
  /** Sends the edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
}

export function SizeDialog({ open, at, now, apply, onClose }: Props) {
  const name = useId();
  const [size, setSize] = useState<number | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (!open) return;
    setSize(now === 'mixed' ? null : shareOf(now));
    setRefused(null);
  }, [open, now]);

  const go = async () => {
    if (!at || size === null) return;
    const why = await apply({ op: 'resize', from: at.from, to: at.to, size: size === 100 ? null : size });
    if (why) setRefused(why);
    else onClose();
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Size of the words"
      description="Next to the words around them, so they still go together when the size of the text changes."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void go()} disabled={size === null}>
            Use this size
          </Button>
        </>
      }
    >
      <fieldset className="flex flex-col" onKeyDown={onEnter(() => void go())}>
        <legend className="sr-only">Size</legend>
        {SIZES.map(([share, words]) => (
          <label key={share} className="flex min-h-9 cursor-pointer items-center gap-2">
            <input type="radio" name={name} data-autofocus={size === share || (size === null && share === 100) || undefined} checked={size === share} onChange={() => setSize(share)} />
            <span style={{ fontSize: `${share / 100}em`, lineHeight: 1.2 }}>{words}</span>
          </label>
        ))}
      </fieldset>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
