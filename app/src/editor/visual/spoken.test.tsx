// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Words in another language than their document (issue #497).
// spoken-view.json is what the shell's mapper answers.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { expect, it, vi } from 'vitest';

import { readClipboard } from './clipboard.ts';
import type { Edit, EditorView } from './model.ts';
import { WordReader, build, paragraphsIn, wordsInView } from './model.ts';
import spoken from './spoken-view.json';
import { VisualEditor } from './VisualEditor.tsx';
import type { Place, VisualEditorHandle } from './VisualEditor.tsx';
import { WordsLanguageDialog } from './WordsLanguageDialog.tsx';

const view = spoken as EditorView;
const at = (piece: string) => view.source.indexOf(piece);
const words = (box: HTMLElement, kind: string) => [...box.querySelectorAll(kind)].map((el) => el.textContent);

it('shows which words are in another language, and says which', () => {
  const places: (Place | null)[] = [];
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onPlace={(p) => places.push(p)} />);
  const said = [...screen.getByRole('textbox').querySelectorAll<HTMLElement>('[lang]')].map((el) => [el.textContent, el.lang, el.title]);
  expect(said).toEqual([
    ['croeso ', 'cy', 'These words are in Welsh.'],
    ['cynnes', 'cy', 'These words are in Welsh.'],
    ['Paris', 'fr', 'These words are in French.'],
    ['agian', 'en', 'These words are in English.'],
  ]);
  act(() => ref.current!.reveal(at('roeso')));
  expect(places.at(-1)?.language).toBe('cy');
  act(() => ref.current!.reveal(at('owne')));
  expect(places.at(-1)?.language).toBeNull();
});

it('checks the spelling of words in the document’s language only', async () => {
  expect(wordsInView(view)).toEqual(['Hello', 'to', 'the', 'towne', 'of', 'agian']);
  expect(wordsInView(view, new WordReader(), 'cy-gb')).toEqual(['Hello', 'croeso', 'cynnes', 'to', 'the', 'towne', 'of']);
  const onSpelling = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  // Those spelt the same elsewhere are wrong there.
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onSpelling={onSpelling} misspelt={new Set(['cynnes', 'towne', 'Paris', 'agian'])} />);
  const box = screen.getByRole('textbox');
  await waitFor(() => expect(words(box, '.q-misspelt')).toEqual(['towne', 'agian']));
  act(() => ref.current!.reveal(at('ynnes')));
  fireEvent.keyDown(box, { key: 'F7' });
  expect(onSpelling).not.toHaveBeenCalled();
  act(() => ref.current!.reveal(at('gian')));
  fireEvent.keyDown(box, { key: 'F7' });
  expect(onSpelling).toHaveBeenCalledWith({ word: 'agian', from: at('agian'), to: at('agian') + 5 });
});

it('leaves out what the grammar check found in them', async () => {
  const [paragraph] = paragraphsIn(build(view).doc);
  const finding = (piece: string) => ({ from: paragraph!.indexOf(piece), to: paragraph!.indexOf(piece) + piece.length, message: '', fixes: [] });
  const grammar = new Map([[paragraph!, [finding('cynnes to'), finding('towne')]]]) as never;
  render(<VisualEditor file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} grammar={grammar} />);
  await waitFor(() => expect(words(screen.getByRole('textbox'), '.q-grammar')).toEqual(['towne']));
});

it('asks for a language, from the one the words have', async () => {
  const user = userEvent.setup();
  const edits: Edit[] = [];
  const dialog = (now: string | null) => <WordsLanguageDialog open at={{ from: 3, to: 9, block: null }} now={now} apply={async (e) => (edits.push(e), null)} onClose={() => {}} />;
  const { rerender } = render(dialog('cy'));
  const list = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Language' });
  expect(list.selectedOptions[0]!.textContent).toBe('Welsh');
  await user.selectOptions(list, 'Latin');
  await user.click(screen.getByRole('button', { name: 'Use this language' }));
  await user.selectOptions(list, 'As the rest of the document');
  await user.click(screen.getByRole('button', { name: 'Use this language' }));
  const range = { op: 'sayLanguage', from: 3, to: 9 };
  await waitFor(() => expect(edits).toEqual([{ ...range, language: 'la' }, { ...range, language: null }]));
  // One the list does not have stays as it is.
  rerender(dialog('eo'));
  expect(list.value).toBe('eo');
});

it('keeps a language in a paste, but none from elsewhere', () => {
  const runs = (html: string) => readClipboard(`<p>${html}</p>`)?.flatMap((b) => (b.type === 'paragraph' ? b.runs : []));
  expect(runs('<span class="q-dress-text" lang="cy">tref</span>')).toEqual([{ text: 'tref', language: 'cy' }]);
  expect(runs('<span lang="EN-GB">theirs</span>')).toBeUndefined();
});
