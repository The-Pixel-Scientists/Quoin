// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Which language the selected words are in (issue #497).

import { useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import { onEnter } from '../../ui/onEnter.ts';
import type { At } from './InsertTools.tsx';
import { WORDS_LANGUAGES } from './language.ts';
import type { Edit } from './model.ts';

interface Props {
  open: boolean;
  /** The selected words, in source bytes. */
  at: At | null;
  /** The code of the language they all have now, or `mixed` when they differ. */
  now: string | null;
  /** Sends the edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  onClose: () => void;
}

export function WordsLanguageDialog({ open, at, now, apply, onClose }: Props) {
  const [language, setLanguage] = useState('');
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (!open) return;
    setLanguage(now === 'mixed' ? '' : (now ?? ''));
    setRefused(null);
  }, [open, now]);

  const go = async () => {
    if (!at) return;
    const why = await apply({ op: 'sayLanguage', from: at.from, to: at.to, language: language || null });
    if (why) setRefused(why);
    else onClose();
  };
  // One that a document has and the list has not.
  const other = language !== '' && !WORDS_LANGUAGES.some(([code]) => code === language);

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title="Language of the words"
      description="Quoin leaves words in another language out of its spelling check, and screen readers read them out in that language."
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => void go()}>
            Use this language
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1 text-sm" onKeyDown={onEnter(() => void go())}>
        <span className="font-medium">Language</span>
        <select
          data-autofocus
          value={language}
          onChange={(e) => setLanguage(e.target.value)}
          className="rounded-md border border-divider bg-surface px-2.5 py-2 font-normal"
        >
          <option value="">As the rest of the document</option>
          {other && <option value={language}>{language}</option>}
          {WORDS_LANGUAGES.map(([code, name]) => (
            <option key={code} value={code}>
              {name}
            </option>
          ))}
        </select>
      </label>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
