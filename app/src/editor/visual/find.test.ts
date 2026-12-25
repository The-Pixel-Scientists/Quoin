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

  it('goes by the words as they are read (#376)', () => {
    const of = (...inlines: [string, boolean, ('strong' | 'emph')[]][]) => {
      let at = 0;
      const texts = inlines.map(([text, exact, marks]) => ({ type: 'text' as const, text, exact, marks, range: { start: at, end: (at += text.length + (exact ? 0 : 1)) } }));
      return build({ source: 'x'.repeat(at), blocks: [{ index: 0, depth: 0, kind: { type: 'paragraph' }, range: { start: 0, end: at }, inlines: texts }] } as unknown as EditorView).doc;
    };
    const signs = of(['From 3', true, []], ['-', false, []], ['9 March, the ', true, []], ['quick', true, ['strong']], [" crew's.", true, []]);
    for (const query of ['3-9', 'the quick crew', 'crew’s']) {
      const [found, ...more] = findIn(signs, query, false);
      expect(more).toEqual([]);
      expect(signs.textBetween(found!.from, found!.to).replaceAll("'", '’')).toBe(query);
    }
    expect(findIn(signs, 'The Quick', true)).toEqual([]);
    // Each is a letter of the paragraph, and not a box of its own.
    expect(signs.firstChild!.firstChild!.text).toBe('From 3-9 March, the ');
  });

  it('finds nothing for an empty query', () => {
    expect(findIn(doc, '', false)).toEqual([]);
  });
});
