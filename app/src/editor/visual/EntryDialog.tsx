// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Marking words for the index or the glossary (issue #307), and changing or
// taking away such a mark. The lists themselves are added with Contents.

import { useId, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import type { Edit, Entry, EntryUse } from './model.ts';

const field = 'rounded-md border border-divider bg-surface px-2.5 py-2 font-normal';

interface Props {
  /** Where the words end. */
  at: number;
  /** The words that were selected. */
  words: string;
  /** The mark to change, or null to make one. */
  use: EntryUse | null;
  /** The marks in this file. */
  there: readonly EntryUse[];
  /** Sends the edit; answers why it was refused, or null. */
  apply: (edit: Edit) => Promise<string | null>;
  /** After a mark of this kind is made. */
  onMade: (type: Entry['type']) => void;
  onClose: () => void;
}

/** Drawn only while it is open. */
export function EntryDialog({ at, words, use, there, apply, onMade, onClose }: Props) {
  const was = use?.entry ?? null;
  const [type, setType] = useState<Entry['type']>(was?.type ?? 'index');
  const [word, setWord] = useState(was?.word ?? words);
  const [under, setUnder] = useState(was?.type === 'index' ? (was.under ?? '') : '');
  const [meaning, setMeaning] = useState(was?.type === 'glossary' ? was.meaning : '');
  const [refused, setRefused] = useState<string | null>(null);
  const names = useId();
  const others = there.filter((e) => e !== use).flatMap((e) => e.entry ?? []);
  const index = type === 'index';
  const known = [...new Set(others.flatMap((e) => (e.type === 'index' ? [e.under ?? e.word] : [])))].sort((a, b) => a.localeCompare(b));
  const explained = index ? undefined : others.find((e) => e.type === 'glossary' && e.word === word.trim());
  const ready = word.trim() !== '' && (index || meaning.trim() !== '');

  const send = async (edit: Edit) => {
    const why = await apply(edit);
    if (why) return setRefused(why);
    if (edit.op === 'insertEntry') onMade(type);
    onClose();
  };
  const go = () => {
    if (!ready) return;
    const entry: Entry = index ? { type, word: word.trim(), ...(under.trim() ? { under: under.trim() } : {}) } : { type: 'glossary', word: word.trim(), meaning: meaning.trim() };
    void send(use ? { op: 'setEntry', from: use.range.start, to: use.range.end, entry } : { op: 'insertEntry', at, entry });
  };

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={use ? 'Change a marked word' : 'Mark a word for the index or glossary'}
      description="An index lists the pages that a word is on. A glossary says what words mean. To print one, put the cursor where it goes and choose Contents."
      actions={
        <>
          {use && (
            <Button className="mr-auto" onClick={() => void send({ op: 'deleteRange', from: use.range.start, to: use.range.end })}>
              Remove the mark
            </Button>
          )}
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={go} disabled={!ready}>
            {use ? 'Save' : 'Mark it'}
          </Button>
        </>
      }
    >
      <div role="radiogroup" aria-label="Which list it is for" className="flex flex-wrap gap-5 text-sm">
        {([['index', 'The index'], ['glossary', 'The glossary']] as const).map(([kind, label]) => (
          <label key={kind} className="flex items-center gap-2">
            <input type="radio" name={`${names}-type`} checked={type === kind} onChange={() => setType(kind)} className="size-4 accent-(--color-accent)" />
            {label}
          </label>
        ))}
      </div>
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        {index ? 'What the index calls it' : 'Word or abbreviation'}
        <input data-autofocus={word === '' || index || undefined} value={word} onChange={(e) => setWord(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && !e.nativeEvent.isComposing && (e.preventDefault(), go())} className={field} />
      </label>
      {index ? (
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Under another word, if you like
          <span className="font-normal text-muted">Such as “north wall” under “harbour”.</span>
          <input list={names} value={under} onChange={(e) => setUnder(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && !e.nativeEvent.isComposing && (e.preventDefault(), go())} className={field} />
          <datalist id={names}>
            {known.map((k) => (
              <option key={k} value={k} />
            ))}
          </datalist>
        </label>
      ) : (
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          What it means
          <textarea rows={3} value={meaning} onChange={(e) => setMeaning(e.target.value)} className={field} />
        </label>
      )}
      {explained && <p className="text-sm text-muted">This word is explained at another place in this file too. The glossary uses the first.</p>}
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
