// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Lists in the cells of a table (issue #441). cell-lists-view.json is what
// the shell's mapper answers.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it } from 'vitest';

import headings from './cell-headings-view.json';
import lists from './cell-lists-view.json';
import { build, toPm, toSourceRange } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { Place, VisualEditorHandle } from './VisualEditor.tsx';

const view = lists as EditorView;
const after = (words: string) => view.source.indexOf(words) + words.length;

function open(view: EditorView = lists as EditorView) {
  const edits: Edit[] = [];
  const places: (Place | null)[] = [];
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="a.typ" view={view} send={async (e) => (edits.push(e), view)} onView={() => {}} onRefused={() => {}} onPlace={(p) => places.push(p)} />);
  const box = screen.getByRole('textbox');
  act(() => box.focus());
  return { edits, places, box, editor: ref.current! };
}

describe('lists in the cells of a table (issue #441)', () => {
  it('draws each item on a line of its own, with its sign and number', () => {
    const { box } = open();
    const [one, two] = [...box.querySelectorAll('.q-cell')];
    const lines = (cell?: Element) => [...cell!.querySelectorAll('.q-line')].map((l) => [l.querySelector('.q-sign')!.textContent, l.textContent, l.getAttribute('style')]);
    expect(lines(one).map(([sign, words]) => [sign, words])).toEqual([['•', '•two leeks'], ['•', '•stock'], ['1.', '1.hot'], ['•', '•']]);
    expect(lines(one)[2]![2]).not.toBe(lines(one)[1]![2]);
    expect(lines(two).map(([, words]) => words)).toEqual(['3.first b', '4.second']);
    expect(two!.textContent).toBe('Need:3.first b4.second¶After');
  });

  it('gives Return, Shift and Return, and Backspace in an item to the shell', async () => {
    const { box, edits, editor } = open();
    act(() => editor.reveal(after('two leeks')));
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.keyDown(box, { key: 'Enter', shiftKey: true });
    await waitFor(() => expect(edits).toHaveLength(2));
    expect(edits).toEqual([{ op: 'returnInCell', at: after('two leeks') }, { op: 'breakLine', at: after('two leeks') }]);
    act(() => editor.reveal(after('two leeks\n    - ')));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'leaveList', at: after('two leeks\n    - ') }));
  });

  it('joins two items when what is between them goes', () => {
    const b = build(view);
    const end = toPm(b, after('two leeks'));
    // The sign is one place, and the end of the line above is before it.
    expect(toSourceRange(b, end, end + 1)).toEqual({ from: after('two leeks'), to: after('two leeks\n    - ') });
    // From the first one on, all of the list goes.
    const start = view.source.indexOf('- two leeks');
    expect(toSourceRange(b, toPm(b, start), end)).toEqual({ from: start, to: after('two leeks') });
  });

  it('says what a line is, and makes another kind of it', async () => {
    const { places, edits, editor } = open();
    act(() => editor.reveal(after('hot')));
    expect(places.at(-1)!.line).toEqual({ type: 'enum_item' });
    act(() => editor.reveal(after('After')));
    expect(places.at(-1)!.line).toEqual({ type: 'paragraph' });
    act(() => editor.setKind({ type: 'listItem' }));
    // The title has no place in a cell.
    act(() => editor.setKind({ type: 'title' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'listInCell', from: after('After'), to: after('After'), kind: { type: 'listItem' } }]));
  });

  it('copies a list as one', () => {
    const { box } = open();
    const cells = [...box.querySelectorAll<HTMLElement>('.q-cell')];
    act(() => {
      getSelection()!.setBaseAndExtent(cells[0]!, 0, cells[1]!, cells[1]!.childNodes.length);
      document.dispatchEvent(new Event('selectionchange'));
    });
    const data: Record<string, string> = {};
    fireEvent.copy(box, { clipboardData: { clearData: () => {}, setData: (type: string, text: string) => (data[type] = text) } });
    expect(data['text/plain']).toBe('- two leeks\n- stock\n  1. hot\n- \tNeed:\n3. first b\n4. second\nAfter');
    const [one, two] = [...new DOMParser().parseFromString(data['text/html']!, 'text/html').querySelectorAll('td')];
    expect(one!.innerHTML).toBe('<ul class="q-block"><li>two leeks</li><li>stock<ol class="q-block"><li>hot</li></ol></li><li></li></ul>');
    expect(two!.querySelector('ol')!.getAttribute('start')).toBe('3');
  });
});

describe('headings in the cells of a table (issue #538)', () => {
  const headed = headings as EditorView;
  const in2 = (words: string) => headed.source.indexOf(words) + words.length;

  it('draws them as headings, without their signs', () => {
    const { box } = open(headed);
    const found = [...box.querySelectorAll('.q-cell [role="heading"]')].map((h) => [h.getAttribute('aria-level'), h.textContent]);
    expect(found).toEqual([
      ['1', 'Skills'],
      ['2', 'Boats'],
    ]);
    expect(box.querySelector('.q-cell .q-chip-locked')).toBeNull();
  });

  it('says that a line is one, and makes one of another', async () => {
    const { places, edits, editor, box } = open(headed);
    act(() => editor.reveal(in2('Boats')));
    expect(places.at(-1)!.line).toEqual({ type: 'heading', level: 2 });
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits).toHaveLength(1));
    act(() => editor.reveal(in2('== ')));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toHaveLength(2));
    act(() => editor.reveal(in2('Plain')));
    act(() => editor.setKind({ type: 'heading', level: 1 }));
    await waitFor(() => expect(edits).toHaveLength(3));
    expect(edits).toEqual([
      { op: 'returnInCell', at: in2('Boats') },
      { op: 'leaveList', at: in2('== ') },
      { op: 'listInCell', from: in2('Plain'), to: in2('Plain'), kind: { type: 'heading', level: 1 } },
    ]);
  });

  it('copies them as headings', () => {
    const { box } = open(headed);
    const cells = [...box.querySelectorAll<HTMLElement>('.q-cell')];
    act(() => {
      getSelection()!.setBaseAndExtent(cells[0]!, 0, cells[1]!, cells[1]!.childNodes.length);
      document.dispatchEvent(new Event('selectionchange'));
    });
    const data: Record<string, string> = {};
    fireEvent.copy(box, { clipboardData: { clearData: () => {}, setData: (type: string, text: string) => (data[type] = text) } });
    const td = new DOMParser().parseFromString(data['text/html']!, 'text/html').querySelector('td')!;
    expect(td.querySelector('h1')!.textContent).toBe('Skills');
    expect(td.querySelector('h2')!.textContent).toBe('Boats');
    expect(td.querySelector('li')!.textContent).toBe('rope');
    expect(data['text/plain']).toBe('Skills\nBoats\n- rope\tPlain');
  });
});
