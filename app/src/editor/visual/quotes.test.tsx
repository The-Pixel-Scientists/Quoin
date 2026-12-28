// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Underlined, raised and lowered words, and quotations set apart from the
// text (issue #198). quotes-view.json is what the shell's mapper answers.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { QuoteTools } from './FigureTools.tsx';
import { build, quotationSource } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { Place, VisualEditorHandle } from './VisualEditor.tsx';
import quotes from './quotes-view.json';

const view = quotes as EditorView;
const at = (piece: string) => view.source.indexOf(piece);

function open() {
  const edits: Edit[] = [];
  const onRefused = vi.fn();
  const places: (Place | null)[] = [];
  const ref = createRef<VisualEditorHandle>();
  render(
    <VisualEditor
      ref={ref}
      file="quotes.typ"
      view={view}
      send={async (e) => {
        edits.push(e);
        return view;
      }}
      onView={() => {}}
      onRefused={onRefused}
      onPlace={(p) => places.push(p)}
    />,
  );
  return { edits, onRefused, places, editor: ref.current!, box: screen.getByRole('textbox') };
}

describe('marks and quotations (issue #198)', () => {
  it('draws a quotation with its paragraphs and who it is from', () => {
    const built = build(view);
    const parts = built.blocks.filter((b) => b.role === 'part');
    expect(parts.map((p) => [built.doc.textBetween(p.pmFrom, p.pmTo), p.source ?? false])).toEqual([
      ['We may say most aptly.', false],
      ['And so on.', false],
      ['Ada Lovelace', true],
      ['Short.', false],
    ]);
    expect(quotationSource(view, parts[0]!.index)).toBe('Ada Lovelace');
    expect(quotationSource(view, parts[3]!.index)).toBeNull();
  });

  it('puts a mark on what is typed next, by button or by key', async () => {
    const { edits, editor, box, places } = open();
    act(() => editor.reveal(at('words here')));
    act(() => editor.toggleMark('super'));
    expect(places.at(-1)?.marks).toEqual(['super']);
    fireEvent.keyDown(box, { key: 'P', code: 'KeyP', ctrlKey: true, shiftKey: true });
    expect(places.at(-1)?.marks).toEqual([]);
    // In the middle of words that have it, the button is on.
    act(() => editor.reveal(at('ined]')));
    expect(places.at(-1)?.marks).toEqual(['underline']);
    expect(edits).toEqual([]);
  });

  it('changes the capitals of the word the cursor is in (issue #385)', async () => {
    const { edits, editor, box } = open();
    const word = at('words here');
    act(() => editor.reveal(word + 2));
    fireEvent.keyDown(box, { key: 'F3', code: 'F3', shiftKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'changeCase', from: word, to: word + 5, case: 'next', word: word + 2 }]));
  });

  it('takes the formatting off the word the cursor is in with Ctrl+Space', async () => {
    const { edits, editor, box } = open();
    const word = at('words here');
    act(() => editor.reveal(word + 2));
    fireEvent.keyDown(box, { key: ' ', code: 'Space', ctrlKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'makePlain', from: word, to: word + 5, word: word + 2 }]));
  });

  it('gives the look of some words to others (issue #458)', async () => {
    const { edits, onRefused, editor, box } = open();
    const [give, copy] = [{ key: 'v', code: 'KeyV', ctrlKey: true, altKey: true }, { key: 'C', code: 'KeyC', ctrlKey: true, shiftKey: true }];
    const word = at('words here');
    act(() => editor.reveal(word + 2));
    fireEvent.keyDown(box, give);
    expect(onRefused).toHaveBeenCalledWith('Copy the look of some words first, then select the words to give it to.');
    act(() => editor.reveal(at('ined]')));
    fireEvent.keyDown(box, copy);
    act(() => editor.reveal(word + 2));
    fireEvent.keyDown(box, give);
    await waitFor(() => expect(edits).toEqual([{ op: 'makeAlike', marks: ['underline'], colour: null, size: null, style: null, from: word, to: word + 5, word: word + 2 }]));
  });

  it('types a space that keeps words on one line with Ctrl+Shift+Space (issue #458)', async () => {
    const { edits, editor, box } = open();
    act(() => editor.reveal(at('words here')));
    fireEvent.keyDown(box, { key: ' ', code: 'Space', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'insertText', at: at('words here'), text: '\u00a0' }]));
  });

  it('makes a paragraph a quotation, and a quotation a paragraph', async () => {
    const { edits, editor, box } = open();
    act(() => editor.reveal(at('words here')));
    fireEvent.keyDown(box, { key: '(', code: 'Digit9', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'setQuotation', first: 0, last: 0, on: true, at: at('words here') }]));
    act(() => editor.reveal(at('may say')));
    act(() => editor.toggleQuotation());
    const index = view.blocks.find((b) => b.range.start === at('#quote'))!.index;
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setQuotation', first: index, last: index, on: false, at: at('may say') }));
    // Backspace at the very start of it does the same.
    act(() => editor.reveal(at('We may')));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toHaveLength(3));
    expect(edits[2]).toEqual({ op: 'setQuotation', first: index, last: index, on: false, at: at('We may') });
  });

  it('leaves a quotation with Enter after its words, and parts them in the middle', async () => {
    const { edits, editor, box, onRefused } = open();
    act(() => editor.reveal(at('.]\n\nH')));
    act(() => editor.reveal(at(']\n\nH')));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits.at(-1)?.op).toBe('startAfter'));
    act(() => editor.reveal(at('may say')));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'splitBlock', at: at('may say') }));
    expect(onRefused).not.toHaveBeenCalled();
  });

  it('adds a paragraph after one that is not the last', async () => {
    const { edits, editor, box } = open();
    const end = at('aptly.') + 6;
    act(() => editor.reveal(end));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'splitBlock', at: end }));
  });

  it('keeps the cursor in the name, which is written before the words', () => {
    const { editor } = open();
    act(() => editor.reveal(at('da Lovelace')));
    expect(editor.selection()?.to).toBe(at('da Lovelace'));
  });

  it('leaves a name with italics in it to its Typst', () => {
    const own = structuredClone(view);
    for (const i of own.blocks.flatMap((b) => b.inlines)) {
      const from = i.type === 'call' ? i.args?.find((a) => a.name === 'attribution') : undefined;
      if (from?.type !== 'content') continue;
      expect(quotationSource(own, own.blocks.findIndex((b) => b.inlines.includes(i)))).toBe('Ada Lovelace');
      for (const words of from.inlines) if (words.type === 'text') words.marks = ['emph'];
      expect(quotationSource(own, own.blocks.findIndex((b) => b.inlines.includes(i)))).toBeNull();
    }
    expect.assertions(2);
  });

  it('says who a quotation is from', async () => {
    const user = userEvent.setup();
    const apply = vi.fn(async () => null);
    render(<QuoteTools from="" block={2} apply={apply} />);
    await user.click(screen.getByRole('button', { name: 'Say who it is from' }));
    await user.type(screen.getByLabelText('From'), 'Ada Lovelace{Enter}');
    await waitFor(() => expect(apply).toHaveBeenCalledWith({ op: 'setQuotationSource', block: 2, words: 'Ada Lovelace' }));
    await waitFor(() => expect(screen.queryByLabelText('From')).toBeNull());
  });
});
