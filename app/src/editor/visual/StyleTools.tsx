// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Paragraph and character styles (issue #17). The styles are the ones the
// document's template declares in quoin.toml, so choosing one changes one
// call in the source: `#note[...]` around a paragraph, or `#term[...]`
// around a few words. Nothing is formatted inline.

import { useState } from 'react';

import type { Edit, Style } from './model.ts';
import type { Place } from './VisualEditor.tsx';

const CLEAR = '\u0000clear';

interface Props {
  styles: { paragraph: Style[]; character: Style[] };
  /** Where the cursor is. */
  place: Place | null;
  /** The selection in source bytes, when the editor has one. */
  selection: () => { from: number; to: number } | null;
  /** Gives the chosen paragraphs a style, or takes theirs away. */
  setStyle: (style: string | null) => void;
  /** Sends an edit. Refusals are reported by the editor. */
  apply: (edit: Edit) => void;
}

export function StyleTools({ styles, place, selection, setStyle, apply }: Props) {
  const [note, setNote] = useState('');
  const paragraph = place?.role === 'block' && !place.title && place.kind.type === 'paragraph' && place.index >= 0;
  const control = 'rounded-md border border-divider bg-surface px-2 py-1 text-sm disabled:opacity-60';

  return (
    <div role="group" aria-label="Styles" className="flex flex-wrap items-center gap-2">
      {styles.paragraph.length > 0 && (
        <select
          aria-label="Paragraph style"
          className={control}
          value={paragraph ? (place.style ?? '') : ''}
          disabled={!paragraph}
          title={paragraph ? undefined : 'Put the cursor in a paragraph to give it a style.'}
          onChange={(e) => {
            if (!paragraph) return;
            setNote('');
            setStyle(e.target.value || null);
          }}
        >
          <option value="">Plain paragraph</option>
          {styles.paragraph.map((s) => (
            <option key={s.name} value={s.name}>
              {s.label}
            </option>
          ))}
        </select>
      )}
      {styles.character.length > 0 && (
        <select
          aria-label="Character style"
          className={control}
          value=""
          onChange={(e) => {
            const sel = selection();
            const chosen = e.target.value;
            if (!sel || !chosen) return;
            if (chosen === CLEAR) {
              setNote('');
              apply({ op: 'clearCharacterStyle', at: sel.from });
            } else if (sel.from === sel.to) {
              setNote('Select the words to style first.');
            } else {
              setNote('');
              apply({ op: 'setCharacterStyle', from: sel.from, to: sel.to, style: chosen });
            }
          }}
        >
          <option value="" disabled>
            Character style…
          </option>
          {styles.character.map((s) => (
            <option key={s.name} value={s.name}>
              {s.label}
            </option>
          ))}
          <option value={CLEAR}>Remove character style</option>
        </select>
      )}
      <span role="status" className="text-sm text-muted">
        {note}
      </span>
    </div>
  );
}
