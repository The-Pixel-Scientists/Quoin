// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { blockAt, build, toPm, toSource } from './model.ts';
import type { EditorView } from './model.ts';
import sample from './sample-view.json';

// sample-view.json is what the shell's mapper answers for a short document
// with a heading, marks, a reference, maths, nested and numbered lists and
// a figure call, so the map is tested against real offsets.
const view = sample as EditorView;
const bytes = (s: string) => new TextEncoder().encode(s).length;

describe('the visual model', () => {
  const built = build(view);

  it('draws text blocks and skips the breaks between them', () => {
    const kinds: string[] = [];
    built.doc.forEach((n) => kinds.push(n.type.name));
    expect(kinds).toEqual(['heading', 'paragraph', 'item', 'item', 'item', 'item', 'paragraph']);
    expect(built.doc.child(0).textContent).toBe('Café notes');
    expect(built.doc.child(2).attrs).toMatchObject({ depth: 0, marker: 'bullet' });
    expect(built.doc.child(3).attrs).toMatchObject({ depth: 1, marker: 'bullet' });
    expect(built.doc.child(4).attrs).toMatchObject({ marker: 'enum' });
  });

  it('keeps marks on text and shows what it does not own as chips', () => {
    const para = built.doc.child(1);
    const chips: string[] = [];
    let bold = '';
    para.forEach((n) => {
      if (n.type.name === 'chip') chips.push(n.attrs['label'] as string);
      if (n.marks.some((m) => m.type.name === 'strong')) bold += n.text ?? '';
    });
    expect(chips).toEqual(['@intro', '$x^2$']);
    expect(bold).toBe('bold');
    expect(built.doc.child(6).firstChild?.type.name).toBe('chip');
  });

  it('maps every character of text to its source byte and back', () => {
    for (const block of built.blocks) {
      for (const run of block.runs) {
        if (run.exactText === undefined) continue;
        let src = run.src.start;
        let pm = run.pmFrom;
        for (const ch of run.exactText) {
          // At the first character the run before wins (see the next test).
          if (pm > run.pmFrom || run === block.runs[0]) expect(toSource(built, pm)).toBe(src);
          expect(toPm(built, src)).toBe(pm);
          src += bytes(ch);
          pm += ch.length;
        }
        expect(toSource(built, run.pmTo)).toBe(run.src.end);
      }
    }
  });

  it('counts bytes, not characters, after an accent', () => {
    const heading = built.blocks[0]!;
    // "= Café notes": the é is two bytes, so " notes" starts at byte 8.
    expect(toSource(built, heading.pmFrom + 'Café'.length)).toBe(2 + bytes('Café'));
    expect(new TextDecoder().decode(new TextEncoder().encode(view.source).slice(0, 2 + bytes('Café')))).toBe('= Café');
  });

  it('types outside the marks at the edge of bold text', () => {
    const para = built.blocks[1]!;
    // Just after "Some ", where the bold run begins.
    const at = toSource(built, para.pmFrom + 'Some '.length);
    expect(at).toBe(20);
    expect(new TextEncoder().encode(view.source)[at!]).toBe('*'.charCodeAt(0));
  });

  it('knows which block a position is in', () => {
    expect(blockAt(built, built.blocks[2]!.pmFrom)?.kind).toEqual({ type: 'list_item' });
    expect(blockAt(built, built.blocks[4]!.pmTo)?.kind).toEqual({ type: 'enum_item' });
  });

  it('gives an empty document a paragraph to type in, at the end of the source', () => {
    const empty = build({ source: '// é\n', blocks: [] });
    expect(empty.doc.childCount).toBe(1);
    expect(toSource(empty, 1)).toBe(bytes('// é\n'));
  });
});
