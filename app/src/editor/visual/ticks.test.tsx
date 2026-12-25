// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Lists to tick off (issue #404).

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { afterEach, expect, it, vi } from 'vitest';

import { readClipboard } from './clipboard.ts';
import { Copier, copiedText } from './copied.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import type { Edit, EditorView } from './model.ts';
import { build, describeLocked } from './model.ts';

afterEach(() => vi.restoreAllMocks());

/** `- ☐ Tea`, then `- ☑ Milk`. */
const view: EditorView = {
  source: '- ☐ Tea\n- ☑ Milk\n',
  blocks: [
    { index: 0, kind: { type: 'tick_item', done: false }, range: { start: 0, end: 9 }, depth: 0, inlines: [{ type: 'text', text: 'Tea', range: { start: 6, end: 9 }, exact: true, marks: [] }] },
    { index: 1, kind: { type: 'break' }, range: { start: 9, end: 10 }, depth: 0, inlines: [] },
    { index: 2, kind: { type: 'tick_item', done: true }, range: { start: 10, end: 20 }, depth: 0, inlines: [{ type: 'text', text: 'Milk', range: { start: 16, end: 20 }, exact: true, marks: [] }] },
  ],
};

function open() {
  const edits: Edit[] = [];
  const ref = createRef<VisualEditorHandle>();
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={async (e) => (edits.push(e), view)} onView={() => {}} onRefused={() => {}} />);
  return { edits, ref, box: screen.getByRole('textbox') };
}

it('ticks an item off at a click on its box', async () => {
  const { edits } = open();
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue({ left: 50, right: 200, top: 0, bottom: 20, width: 150, height: 20, x: 50, y: 0, toJSON: () => ({}) });
  fireEvent.mouseDown(document.querySelector('.q-tick')!, { clientX: 38, clientY: 8 });
  await waitFor(() => expect(edits).toEqual([{ op: 'setTick', block: 0, done: true }]));
  fireEvent.mouseDown(document.querySelector('.q-done')!, { clientX: 38, clientY: 8 });
  await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setTick', block: 2, done: false }));
});

it('is a paragraph again after Backspace at the start of its words', async () => {
  const { edits, ref, box } = open();
  act(() => ref.current!.reveal(6));
  fireEvent.keyDown(box, { key: 'Backspace' });
  await waitFor(() => expect(edits).toEqual([{ op: 'setBlockKind', block: 0, kind: { type: 'paragraph' } }]));
});

it('is copied with its boxes, and read back', () => {
  const { doc } = build(view);
  expect(copiedText(doc.slice(0, doc.content.size))).toBe('- ☐ Tea\n- ☑ Milk');
  const out = document.createElement('div');
  out.append(new Copier(() => null).serializeFragment(doc.content));
  expect([...out.querySelectorAll('ul > li')].map((li) => li.textContent)).toEqual(['☐ Tea', '☑ Milk']);
});

it('is read from Google Docs and from GitHub', () => {
  const both = [{ type: 'list', items: [[{ type: 'paragraph', runs: [{ text: '☐ Tea' }] }], [{ type: 'paragraph', runs: [{ text: '☑ Milk' }] }]] }];
  const docs = '<ul><li role="checkbox" aria-checked="false"><img src="data:image/png;base64,AA=="><p><span>Tea</span></p></li><li role="checkbox" aria-checked="true"><p><span>Milk</span></p></li></ul>';
  expect(readClipboard(docs)).toEqual(both);
  const hub = '<ul><li class="task-list-item"><input type="checkbox" disabled=""> Tea</li><li class="task-list-item"><input type="checkbox" checked=""> Milk</li></ul>';
  expect(readClipboard(hub)).toEqual(both);
});

it('has a name for the rule that prints the boxes', () => {
  expect(describeLocked('#show list: it => if it.children.all(i => i.text.starts-with(regex("[☐☑☒]"))) { it } else { it }')).toBe('Boxes to tick in place of bullets');
});
