// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A template's prompts in the visual editor (issue #363): what to write
// where, until something is written.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { EditorView as PMView } from 'prosemirror-view';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { VisualEditor } from './VisualEditor.tsx';
import type { Place, VisualEditorHandle } from './VisualEditor.tsx';
import type { Edit, EditorView } from './model.ts';
import sample from './prompts-view.json';

const view = sample as unknown as EditorView;
const at = (words: string) => view.source.indexOf(words);
const all = (words: string) => ({ from: at(words), to: at(words) + words.length });
const DEAR = 'Dear name,';
const WHY = 'Say why you are writing.';
const STORY = 'Another story';

function setup(start: number, view = sample as unknown as EditorView) {
  const edits: Edit[] = [];
  const place: { now: Place | null } = { now: null };
  const send = async (edit: Edit) => {
    edits.push(edit);
    return view;
  };
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={send} onView={() => {}} onRefused={() => {}} onPlace={(p) => (place.now = p)} misspelt={new Set(['Dear', 'Yours'])} />);
  const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
  const go = (to: number) => act(() => ref.current!.reveal(to));
  go(start);
  return { box, edits, go, place, chosen: () => ref.current!.selection(), press: (key: string, more = {}) => fireEvent.keyDown(box, { key, ...more }) };
}

describe('prompts in the visual editor', () => {
  it('says what to write in grey, and does not check its spelling', () => {
    const { box } = setup(0);
    expect([...box.querySelectorAll('.q-prompt')].map((p) => p.textContent)).toEqual([DEAR, WHY, 'Your name', STORY]);
    expect([...box.querySelectorAll('.q-misspelt')].map((p) => p.textContent)).toEqual(['Yours']);
    expect(box.textContent).not.toContain('prompt');
  });

  it('is chosen as a whole wherever the cursor lands in it, so typing takes its place', async () => {
    const { chosen, edits, go, press } = setup(at(DEAR) + 3);
    expect(chosen()).toMatchObject(all(DEAR));
    // From before its brackets too, where the shell may put the cursor.
    go(at('#prompt[Say'));
    expect(chosen()).toMatchObject(all(WHY));
    press('Backspace');
    await waitFor(() => expect(edits).toEqual([{ op: 'deleteRange', ...all(WHY) }]));
  });

  it('goes on to the prompt with Enter, and makes an empty line of one', async () => {
    const { chosen, edits, press } = setup(at('News') + 4);
    press('Enter');
    expect(chosen()).toMatchObject(all(DEAR));
    expect(edits).toEqual([]);
    press('Enter');
    await waitFor(() => expect(edits).toEqual([{ op: 'deleteRange', ...all(DEAR) }]));
  });

  it('shows a prompt for a heading as one, and Enter above it goes on with the section (#365)', async () => {
    const { box, chosen, edits, go, place, press } = setup(at(STORY));
    expect(box.querySelector('h2.q-prompt')?.textContent).toBe(STORY);
    expect(chosen()).toMatchObject(all(STORY));
    expect(place.now?.promptLevel).toBe(2);
    const end = at('More news.') + 10;
    go(end);
    press('Tab');
    expect(chosen()).toMatchObject(all(STORY));
    go(end);
    press('Enter');
    await waitFor(() => expect(edits).toEqual([{ op: 'splitBlock', at: end }]));
  });

  it('goes past the heading that a slot starts with, to the first prompt in it (#365)', () => {
    const { chosen, press } = setup(at('Tides') + 5);
    press('Tab');
    expect(chosen()).toMatchObject(all(DEAR));
  });

  it('leaves a prompt with the arrow keys and Tab', () => {
    const atEdge = vi.spyOn(PMView.prototype, 'endOfTextblock').mockReturnValue(true);
    try {
      const { chosen, go, press } = setup(at(DEAR));
      press('ArrowRight');
      expect(chosen()).toMatchObject(all(WHY));
      press('ArrowDown');
      expect(chosen()!.from).toBe(at('Yours,'));
      go(at(WHY));
      press('ArrowUp');
      expect(chosen()).toMatchObject(all(DEAR));
      press('ArrowLeft');
      expect(chosen()!.from).toBe(at('News') + 4);
      // From the end of a line of writing too, where a list or a table may be before it.
      go(at('News') + 4);
      press('Tab');
      expect(chosen()).toMatchObject(all(DEAR));
      press('Tab');
      expect(chosen()).toMatchObject(all(WHY));
      press('Tab');
      expect(chosen()).toMatchObject(all('Your name'));
      press('Tab', { shiftKey: true });
      press('Tab', { shiftKey: true });
      expect(chosen()!.from).toBeLessThan(at('Your name'));
    } finally {
      atEdge.mockRestore();
    }
  });
});
