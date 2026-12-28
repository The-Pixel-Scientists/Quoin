// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Spelling suggestions for one word (issue #22): pick a spelling, add the
// word to the document's own words, say it is in another language, or leave it. Opened with F7 on a word
// or a right-click on an underlined one.

import { useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';

interface Props {
  /** The word asked about and where it is, in source bytes; null when closed. */
  word: { word: string; from: number; to: number } | null;
  /** Whether the dictionary knows the word. */
  known: boolean;
  suggest: (word: string) => Promise<string[]>;
  /** Replaces the word; answers why it was refused, or null. */
  replace: (from: number, to: number, text: string) => Promise<string | null>;
  addWord: (word: string) => Promise<void>;
  /** Asks which language the word is in (issue #497). */
  another: (from: number, to: number) => void;
  onClose: () => void;
}

export function SpellingDialog({ word, known, suggest, replace, addWord, another, onClose }: Props) {
  const [options, setOptions] = useState<string[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    setOptions(null);
    setProblem(null);
    if (!word) return;
    let live = true;
    suggest(word.word).then(
      (got) => live && setOptions(got),
      () => live && setOptions([]),
    );
    return () => {
      live = false;
    };
  }, [word, suggest]);

  const choose = async (text: string) => {
    if (!word) return;
    const why = await replace(word.from, word.to, text);
    if (why) setProblem(why);
    else onClose();
  };
  const add = async () => {
    if (!word) return;
    try {
      await addWord(word.word);
      onClose();
    } catch (e) {
      setProblem(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <Dialog
      open={word !== null}
      onOpenChange={(o) => !o && onClose()}
      title={word ? `Spelling: “${word.word}”` : 'Spelling'}
      description={known ? 'The dictionary knows this word.' : 'The dictionary does not know this word.'}
      actions={
        <>
          <Button onClick={onClose}>Leave it</Button>
          {!known && word && <Button onClick={() => another(word.from, word.to)}>It is in another language…</Button>}
          {!known && <Button onClick={() => void add()}>Add to this document’s words</Button>}
        </>
      }
    >
      {options === null ? (
        <p className="text-sm text-muted">Looking for spellings…</p>
      ) : options.length === 0 ? (
        <p className="text-sm text-muted">No suggestions.</p>
      ) : (
        <ul aria-label="Suggested spellings" className="flex flex-wrap gap-2">
          {options.map((o, n) => (
            <li key={o}>
              <Button variant={n === 0 ? 'primary' : undefined} data-autofocus={n === 0 ? true : undefined} onClick={() => void choose(o)}>
                {o}
              </Button>
            </li>
          ))}
        </ul>
      )}
      {problem && (
        <p role="alert" className="text-sm text-danger">
          {problem}
        </p>
      )}
    </Dialog>
  );
}
