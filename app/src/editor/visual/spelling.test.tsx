// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Spelling in the visual editor (issue #22).

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { WordReader, build, wordAt, wordsIn, wordsInView } from './model.ts';
import type { EditorView } from './model.ts';
import { SpellingDialog } from './SpellingDialog.tsx';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const source = 'A recieve of the *bold* café’s word.\n';
const bytes = (s: string) => new TextEncoder().encode(s).length;
const view: EditorView = {
  source,
  blocks: [
    {
      index: 0,
      kind: { type: 'paragraph' },
      range: { start: 0, end: bytes(source) - 1 },
      depth: 0,
      inlines: [
        { type: 'text', text: 'A recieve of the ', range: { start: 0, end: 17 }, exact: true, marks: [] },
        { type: 'text', text: 'bold', range: { start: 18, end: 22 }, exact: true, marks: ['strong'] },
        { type: 'text', text: ' café’s word.', range: { start: 23, end: bytes(source) - 1 }, exact: true, marks: [] },
      ],
    },
  ],
};

describe('words', () => {
  it('splits on anything but letters, keeping apostrophes inside a word', () => {
    expect(wordsIn("It's the cafés’ 2nd go -- well-known")).toEqual([
      { word: "It's", index: 0 },
      { word: 'the', index: 5 },
      { word: 'cafés', index: 9 },
      { word: 'nd', index: 17 },
      { word: 'go', index: 20 },
      { word: 'well', index: 26 },
      { word: 'known', index: 31 },
    ]);
    expect(wordsInView(view)).toEqual(['A', 'recieve', 'of', 'the', 'bold', 'café’s', 'word']);
  });

  it('looks through a paragraph again only when it reads differently (#314)', () => {
    const words = new WordReader();
    const first = words.next().read('The tide turned');
    expect(first).toEqual(wordsIn('The tide turned'));
    expect(words.next().read('The tide turned')).toBe(first);
    words.next();
    expect(words.next().read('The tide turned')).not.toBe(first);
  });

  it('finds the word at a position', () => {
    const built = build(view);
    expect(wordAt(built.doc, 5)).toEqual({ word: 'recieve', from: 3, to: 10 });
    expect(wordAt(built.doc, 2)).toEqual({ word: 'A', from: 1, to: 2 });
  });
});

describe('underlines and suggestions', () => {
  it('underlines misspelt words and asks about one with F7 or a right-click', async () => {
    const onSpelling = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    const { rerender } = render(<VisualEditor ref={ref} file="a.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onSpelling={onSpelling} />);
    const box = screen.getByRole('textbox', { name: 'Visual editor for a.typ' });
    expect(box.getAttribute('spellcheck')).toBe('false');
    expect(box.querySelectorAll('.q-misspelt')).toHaveLength(0);
    rerender(<VisualEditor ref={ref} file="a.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onSpelling={onSpelling} misspelt={new Set(['recieve'])} />);
    await waitFor(() => expect([...box.querySelectorAll('.q-misspelt')].map((e) => e.textContent)).toEqual(['recieve']));

    act(() => ref.current!.reveal(5));
    fireEvent.keyDown(box, { key: 'F7' });
    expect(onSpelling).toHaveBeenLastCalledWith({ word: 'recieve', from: 2, to: 9 });

    act(() => ref.current!.reveal(bytes('A recieve of the *bold* caf')));
    fireEvent.keyDown(box, { key: 'F7' });
    expect(onSpelling).toHaveBeenLastCalledWith({ word: 'café’s', from: 24, to: 24 + bytes('café’s') });
  });

  it('offers spellings, replaces the word, or adds it to the document', async () => {
    const replace = vi.fn(async () => null);
    const addWord = vi.fn(async () => {});
    const another = vi.fn();
    const onClose = vi.fn();
    const word = { word: 'recieve', from: 2, to: 9 };
    const { rerender } = render(<SpellingDialog word={word} known={false} suggest={async () => ['receive', 'relieve']} replace={replace} another={another} addWord={addWord} onClose={onClose} />);
    const user = userEvent.setup();
    const list = await screen.findByRole('list', { name: 'Suggested spellings' });
    expect(list.textContent).toBe('receiverelieve');
    const result = await axe.run(screen.getByRole('dialog'));
    expect(result.violations.map((v) => v.id)).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'receive' }));
    expect(replace).toHaveBeenCalledWith(2, 9, 'receive');
    expect(onClose).toHaveBeenCalledTimes(1);

    rerender(<SpellingDialog word={{ ...word }} known={false} suggest={async () => []} replace={replace} another={another} addWord={addWord} onClose={onClose} />);
    expect(await screen.findByText('No suggestions.')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Add to this document’s words' }));
    expect(addWord).toHaveBeenCalledWith('recieve');
    await user.click(screen.getByRole('button', { name: 'It is in another language…' }));
    expect(another).toHaveBeenCalledWith(2, 9);
  });

  it('says why a replacement was refused', async () => {
    render(<SpellingDialog word={{ word: 'x', from: 0, to: 1 }} known={false} suggest={async () => ['ex']} replace={async () => 'That part is Typst.'} another={() => {}} addWord={async () => {}} onClose={() => {}} />);
    await userEvent.setup().click(await screen.findByRole('button', { name: 'ex' }));
    expect((await screen.findByRole('alert')).textContent).toBe('That part is Typst.');
  });
});
