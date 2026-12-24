// SPDX-License-Identifier: AGPL-3.0-or-later
//
// One finding of the grammar check (issue #288): why it was found, what could
// stand there instead, and a way to have it left alone in this document.
// Opened with the same key and click as the spellings.

import { useEffect, useState } from 'react';

import { Button } from '../../fairfold/Button.tsx';
import { Dialog } from '../../fairfold/dialog/Dialog.tsx';
import type { GrammarAsked } from './VisualEditor.tsx';

interface Props {
  /** The finding asked about; null when closed. */
  asked: GrammarAsked | null;
  /** Replaces the words; answers why it was refused, or null. */
  replace: (from: number, to: number, text: string) => Promise<string | null>;
  /** Leaves it alone in this document from now on. */
  ignore: (asked: GrammarAsked) => Promise<void>;
  onClose: () => void;
}

export function GrammarDialog({ asked, replace, ignore, onClose }: Props) {
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => setProblem(null), [asked]);

  const choose = async (text: string) => {
    if (!asked?.at) return;
    const why = await replace(asked.at.from, asked.at.to, text);
    if (why) setProblem(why);
    else onClose();
  };
  const leave = async () => {
    if (!asked) return;
    try {
      await ignore(asked);
      onClose();
    } catch (e) {
      setProblem(e instanceof Error ? e.message : String(e));
    }
  };

  const instead = asked?.finding.instead ?? [];
  return (
    <Dialog
      open={asked !== null}
      onOpenChange={(o) => !o && onClose()}
      title={asked ? `Grammar: “${asked.words}”` : 'Grammar'}
      description={asked?.finding.why ?? ''}
      actions={
        <>
          <Button onClick={onClose}>Leave it</Button>
          <Button onClick={() => void leave()}>Ignore in this document</Button>
        </>
      }
    >
      {instead.length === 0 ? (
        <p className="text-sm text-muted">No suggestions.</p>
      ) : asked?.at ? (
        <ul aria-label="Suggestions" className="flex flex-wrap gap-2">
          {instead.map((o, n) => (
            <li key={o}>
              <Button variant={n === 0 ? 'primary' : undefined} data-autofocus={n === 0 ? true : undefined} onClick={() => void choose(o)}>
                {o}
              </Button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-sm text-muted">Quoin can’t change these words in one go. Try: {instead.join(', ')}</p>
      )}
      {problem && (
        <p role="alert" className="text-sm text-danger">
          {problem}
        </p>
      )}
    </Dialog>
  );
}
