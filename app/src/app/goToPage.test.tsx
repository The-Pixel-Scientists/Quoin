// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The page the cursor is on, how many words are selected, and going to a
// page (issue #386).

import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { beforeEach, expect, it, vi } from 'vitest';

import type { EditorView } from '../editor/visual/model.ts';
import { VisualEditor } from '../editor/visual/VisualEditor.tsx';
import type { VisualEditorHandle } from '../editor/visual/VisualEditor.tsx';
import quotes from '../editor/visual/quotes-view.json';
import { App } from './App.tsx';
import { type Backend, sampleBackend } from './backend.ts';

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('quoin.mode', 'basic');
});

it('says which page the cursor is on, and goes to another', async () => {
  const text = '= Tides\n\nThe sea comes in.\n';
  const pageStart = vi.fn(async (_: number) => ({ file: 'main.typ', offset: 9 }));
  const backend: Backend = {
    ...sampleBackend(),
    open: async () => ({ name: 'doc', root: '/doc', main: 'main.typ', files: ['main.typ'] }),
    read: async () => text,
    compile: async () => ({ diagnostics: [], millis: 1, pages: ['a', 'b', 'c'].map((hash) => ({ hash, width: 420, height: 595, svg: '<svg></svg>' })) }),
    visual: false,
    jumpFromCursor: async (_, offset) => [{ page: offset < 9 ? 0 : 2, x: 72, y: 72 }],
    pageStart,
  };
  render(<App backend={backend} />);
  const user = userEvent.setup();
  const box = (await screen.findByRole('textbox', { name: 'Text of main.typ' })) as HTMLTextAreaElement;
  await user.click(box);
  await user.keyboard('{Control>}{Home}{/Control}');
  act(() => box.setSelectionRange(0, 0));
  await user.click(await screen.findByRole('button', { name: /of 3$|^3 pages$/ }));
  const page = await screen.findByRole('textbox', { name: 'Page, from 1 to 3' });
  await user.type(page, '4{Enter}');
  expect(await screen.findByText('There are pages 1 to 3.')).toBeTruthy();
  await user.clear(page);
  await user.type(page, '3{Enter}');
  await waitFor(() => expect(pageStart).toHaveBeenCalledWith(2));
  await waitFor(() => expect(box.selectionStart).toBe(9));
  await waitFor(() => expect([...document.querySelectorAll('footer button')].map((b) => b.textContent)).toEqual(['Page 3 of 3']));
  await user.keyboard('{Control>}g{/Control}');
  expect(await screen.findByRole('dialog', { name: 'Go to a page' })).toBeTruthy();
});

it('says how many words are selected', async () => {
  const view = quotes as EditorView;
  const ref = createRef<VisualEditorHandle>();
  const chosen: number[] = [];
  render(<VisualEditor ref={ref} file="quotes.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onChosen={(n) => chosen.push(n)} />);
  act(() => ref.current!.reveal(view.source.indexOf('We may say')));
  expect(chosen.at(-1)).toBe(0);
  act(() => void ref.current!.find('may say most', false, 0));
  await waitFor(() => expect(chosen.at(-1)).toBe(3));
});
