// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { build } from './model.ts';
import type { EditorView } from './model.ts';
import { findIn } from './find.ts';
import sample from './sample-view.json';

describe('finding words (#125)', () => {
  const doc = build(sample as unknown as EditorView).doc;

  it('finds every match, with or without case', () => {
    const text = doc.textContent;
    const word = text.match(/[A-Za-z]{4,}/)![0];
    const all = findIn(doc, word.toLowerCase(), false);
    expect(all.length).toBeGreaterThan(0);
    for (const f of all) expect(doc.textBetween(f.from, f.to).toLowerCase()).toBe(word.toLowerCase());
    expect(findIn(doc, word.toUpperCase(), true)).toEqual([]);
  });

  it('finds nothing for an empty query', () => {
    expect(findIn(doc, '', false)).toEqual([]);
  });
});
