// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Paragraph and character styles (issue #17). styles-view.json is what the
// shell's mapper answers for a document whose quoin.toml declares a `note`
// and `key-point` paragraph style and a `term` character style.

import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { describe, expect, it, vi } from 'vitest';

import { blockAt, build, toSource } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { StyleTools } from './StyleTools.tsx';
import type { Place } from './VisualEditor.tsx';
import stored from './styles-view.json';

const view = stored as unknown as EditorView;
const bytes = (s: string) => new TextEncoder().encode(s).length;
const at = (piece: string) => bytes(view.source.slice(0, view.source.indexOf(piece)));

describe('styles in the visual editor (issue #17)', () => {
  const built = build(view);
  const paras = built.blocks.filter((b) => b.role === 'block' && b.kind.type === 'paragraph' && b.editable);

  it('shows a styled paragraph’s text, not its call, and knows its style', () => {
    const note = paras.find((b) => b.style === 'note')!;
    expect(built.doc.textBetween(note.pmFrom, note.pmTo)).toBe('A note on method.');
    expect(note.src.start).toBe(at('[A note'));
    // Typing at the start lands inside the brackets.
    expect(toSource(built, note.pmFrom)).toBe(at('A note'));
    const dom = built.doc.nodeAt(note.pmFrom - 1)!;
    expect(dom.attrs['style']).toBe('note');
  });

  it('shows a character style’s words in the run, marked with the style', () => {
    const plain = paras.find((b) => !b.style)!;
    expect(built.doc.textBetween(plain.pmFrom, plain.pmTo)).toBe('Plain words with a term in them.');
    const termAt = plain.pmFrom + 'Plain words with a '.length;
    const node = built.doc.nodeAt(termAt)!;
    expect(node.text).toBe('term');
    expect(node.marks.map((m) => [m.type.name, m.attrs['name']])).toEqual([['cstyle', 'term']]);
    expect(toSource(built, termAt + 2)).toBe(at('term]') + 2);
    expect(blockAt(built, termAt)).toBe(plain);
  });
});

describe('style tools', () => {
  const styles = view.styles!;
  const paragraph = (style?: string): Place => ({ index: 3, kind: { type: 'paragraph' }, role: 'block', style });

  it('lists the template’s styles and changes a paragraph’s by one edit', async () => {
    const edits: Edit[] = [];
    const { container } = render(<StyleTools styles={styles} place={paragraph('note')} selection={() => ({ from: 5, to: 5 })} apply={(e) => edits.push(e)} />);
    const user = userEvent.setup();
    const box = screen.getByRole('combobox', { name: 'Paragraph style' }) as HTMLSelectElement;
    expect([...box.options].map((o) => o.text)).toEqual(['Plain paragraph', 'Note', 'Key point']);
    expect(box.value).toBe('note');
    await user.selectOptions(box, 'Key point');
    await user.selectOptions(box, 'Plain paragraph');
    expect(edits).toEqual([
      { op: 'setParagraphStyle', block: 3, style: 'key-point' },
      { op: 'setParagraphStyle', block: 3, style: null },
    ]);
    const result = await axe.run(container);
    expect(result.violations.map((v) => v.id)).toEqual([]);
  });

  it('styles selected words, asks for a selection first, and takes a style away', async () => {
    const apply = vi.fn();
    let sel = { from: 4, to: 4 };
    render(<StyleTools styles={styles} place={paragraph()} selection={() => sel} apply={apply} />);
    const user = userEvent.setup();
    const box = screen.getByRole('combobox', { name: 'Character style' });
    await user.selectOptions(box, 'Term');
    expect(apply).not.toHaveBeenCalled();
    expect(screen.getByRole('status').textContent).toBe('Select the words to style first.');
    sel = { from: 4, to: 9 };
    await user.selectOptions(box, 'Term');
    await user.selectOptions(box, 'Remove character style');
    expect(apply.mock.calls.map((c) => c[0])).toEqual([
      { op: 'setCharacterStyle', from: 4, to: 9, style: 'term' },
      { op: 'clearCharacterStyle', at: 4 },
    ]);
    expect(screen.getByRole('status').textContent).toBe('');
  });

  it('offers paragraph styles only in a paragraph', () => {
    render(<StyleTools styles={styles} place={{ index: 0, kind: { type: 'heading', level: 1 }, role: 'block' }} selection={() => null} apply={() => {}} />);
    expect((screen.getByRole('combobox', { name: 'Paragraph style' }) as HTMLSelectElement).disabled).toBe(true);
    expect(within(screen.getByRole('group', { name: 'Styles' })).getAllByRole('combobox')).toHaveLength(2);
  });
});
