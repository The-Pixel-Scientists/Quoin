// SPDX-License-Identifier: AGPL-3.0-or-later
//
// One box round several blocks (issue #454). boxes-view.json is what the
// shell's mapper answers for a heading, a paragraph and a list in one.

import { act, fireEvent, render, waitFor, within } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import boxes from './boxes-view.json';
import { KEPT, boxed, boxRound, build, inColumns, inLastLine, lastFigure } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { PLAIN_LOOK, styleSheet } from './styleLook.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const view = boxes as unknown as EditorView;
const at = (words: string) => view.source.indexOf(words);
const starts = view.blocks.find((b) => b.boxStarts)!.index;
const ends = view.blocks.find((b) => b.boxStarts === false)!.index;
/** The same, where the style `note` puts a colour behind its words. */
const shaded: EditorView = { ...view, styles: { ...view.styles!, paragraph: view.styles!.paragraph.map((s) => ({ ...s, look: { ...PLAIN_LOOK, fill: s.name === 'note' ? '#eef2f7' : null } })) } };

function open(shown = view) {
  const edits: Edit[] = [];
  const onPlace = vi.fn();
  const onThing = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  const { container } = render(
    <VisualEditor
      ref={ref}
      file="main.typ"
      view={shown}
      send={async (e) => {
        edits.push(e);
        return shown;
      }}
      onView={() => {}}
      onRefused={() => {}}
      onPlace={onPlace}
      onThing={onThing}
    />,
  );
  return { edits, onPlace, onThing, editor: ref.current!, box: within(container).getByRole('textbox') };
}

describe('a box round several blocks (issue #454)', () => {
  it('draws its two ends, and puts a piece of it behind each block between them', () => {
    const { box } = open();
    expect([...box.querySelectorAll('.q-edge')].map((n) => n.getAttribute('aria-label'))).toEqual(['Note: the box starts here', 'Note: the box ends here']);
    expect([...box.querySelectorAll<HTMLElement>('.q-held')].map((n) => [n.textContent, n.dataset['box']])).toEqual(['What you need', 'Bring this.', 'A coat', 'A map'].map((words) => [words, 'note']));
    expect(boxed(build(view).doc)).toHaveLength(4);
  });

  it('says which box the cursor is in', () => {
    const { editor, onPlace, onThing } = open();
    act(() => editor.reveal(at('A coat')));
    expect(onPlace).toHaveBeenLastCalledWith(expect.objectContaining({ box: 'note', kind: { type: 'list_item' } }));
    act(() => editor.reveal(at('Back by')));
    expect(onPlace).toHaveBeenLastCalledWith(expect.objectContaining({ box: undefined }));
    const built = build(view);
    expect(built.blocks.map((b) => boxRound(built, b)?.index)).toEqual([undefined, ...Array<number>(6).fill(starts).with(5, ends), undefined]);
    act(() => editor.reveal(at('#note[')));
    expect(onThing).toHaveBeenLastCalledWith('Box');
  });

  it.each([
    ['Backspace before what comes first in it', 'What you', 'Backspace', starts],
    ['Backspace after it', 'Back by', 'Backspace', ends],
  ])('selects the edge at %s, and takes the box off at the next press', async (_, words, key, block) => {
    const { box, edits, editor, onThing } = open();
    act(() => editor.reveal(at(words)));
    fireEvent.keyDown(box, { key });
    await waitFor(() => expect(onThing).toHaveBeenLastCalledWith('Box'));
    expect(edits).toEqual([]);
    fireEvent.keyDown(box, { key });
    await waitFor(() => expect(edits).toEqual([{ op: 'setParagraphStyle', block, style: null, around: true }]));
  });

  it('goes once round a whole list', async () => {
    const plain: EditorView = { ...shaded, blocks: shaded.blocks.filter((b) => b.boxStarts === undefined) };
    const { edits, editor } = open(plain);
    act(() => editor.reveal(at('A map')));
    await act(() => editor.setStyle('note'));
    // With nothing selected, the whole list.
    const items = view.blocks.filter((b) => b.kind.type === 'list_item').map((b) => b.index);
    expect(edits).toEqual([{ op: 'setParagraphStyle', block: items[0], last: items[1], style: 'note', around: true }]);
    act(() => editor.reveal(at('Back by')));
    await act(() => editor.setStyle('note'));
    // A paragraph has the style itself.
    expect(edits.at(-1)).toEqual({ op: 'setParagraphStyle', block: view.blocks.at(-1)!.index, style: 'note' });
  });

  it('comes off or gets another style as one, from anywhere in it', async () => {
    const { edits, editor } = open(shaded);
    act(() => editor.reveal(at('A coat')));
    await act(() => editor.setStyle(null));
    await act(() => editor.setStyle('key-point', true));
    expect(edits).toEqual([
      { op: 'setParagraphStyle', block: starts, style: null, around: true },
      { op: 'setParagraphStyle', block: starts, style: 'key-point', around: true },
    ]);
  });

  it('lets go of an empty last line with Return, as a list does', async () => {
    const raw = view.source.replace('- A map\n\n]', '- A map\n\n\n]');
    const line = view.blocks[ends - 1]!;
    // An empty line more before the end.
    const move = (n: number, i: number) => (i >= ends ? n + 1 : n);
    const longer: EditorView = { ...view, source: raw, blocks: view.blocks.map((b, i) => ({ ...b, range: { start: move(b.range.start, i), end: move(b.range.end, i === line.index ? ends : i) }, inlines: i > ends ? [] : b.inlines })) };
    const { box, edits, editor } = open(longer);
    const empty = line.range.start + 2;
    act(() => editor.reveal(empty));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits).toMatchObject([{ op: 'deleteRange', from: empty, to: empty + 1 }, { op: 'startAfter', block: ends }]));
  });

  it('has a way out of one that ends the document', () => {
    const last: EditorView = { ...view, blocks: view.blocks.slice(0, ends + 1) };
    const built = build(last);
    expect(lastFigure(built.doc)).toBe(ends);
    const item = built.blocks.findLast((b) => b.editable)!;
    expect(inLastLine(built, item.pmTo)).toBe(true);
    expect(inLastLine(built, built.blocks[1]!.pmTo)).toBe(false);
  });

  it('is drawn as its style looks, its headings no smaller', () => {
    const css = styleSheet({ character: [], paragraph: [{ name: 'note', label: 'Note', look: { ...PLAIN_LOOK, fill: '#eef2f7', bar: '#006280', size: 9 } }] });
    const [paragraph, box] = css.split('\n');
    expect(paragraph).toContain('.q-styled[data-style="note"]{');
    expect(box).toContain('.q-visual [data-box="note"]{');
    expect(box).toContain('--q-fill:#eef2f7;--q-bar:2px solid #006280');
    expect(box).toContain('[data-box="note"]:is(.q-paragraph,.q-item){font-size:0.82em}');
  });
});

describe('what is kept on one page (issue #455)', () => {
  const kept: EditorView = { ...view, blocks: view.blocks.map((b) => (b.boxStarts === undefined ? b : { ...b, style: KEPT })) };

  it('says so at its edge, and is no box to give a style', async () => {
    const { box, edits, editor, onPlace, onThing } = open(kept);
    expect(box.querySelector('.q-edge-label')?.textContent).toBe('Kept on one page');
    expect(box.querySelector('.q-edge')?.getAttribute('aria-label')).toBe('What follows is kept on one page');
    act(() => editor.reveal(at('A coat')));
    expect(onPlace).toHaveBeenLastCalledWith(expect.objectContaining({ box: undefined, kept: true }));
    await act(() => editor.setStyle('note', true));
    expect(edits).toEqual([expect.objectContaining({ op: 'setParagraphStyle', style: 'note', around: true })]);
    expect((edits[0] as { block: number }).block).toBeGreaterThan(starts);
    act(() => editor.reveal(at('#note[')));
    expect(onThing).toHaveBeenLastCalledWith('Kept on one page');
  });

  it('keeps a whole list, and lets it run over again', async () => {
    const { edits, editor } = open(kept);
    act(() => editor.reveal(at('A coat')));
    await act(() => editor.keepTogether(true));
    expect(edits).toEqual([]);
    await act(() => editor.keepTogether(false));
    expect(edits).toEqual([{ op: 'setParagraphStyle', block: starts, style: null, around: true }]);

    const boxedOnly = open();
    act(() => boxedOnly.editor.reveal(at('A coat')));
    await act(() => boxedOnly.editor.keepTogether(true));
    const [edit] = boxedOnly.edits as { block: number; last: number }[];
    expect(edit).toMatchObject({ op: 'setParagraphStyle', style: KEPT, around: true });
    expect(edit!.last).toBeGreaterThan(edit!.block);
  });
});

describe('part of a page in columns (issue #501)', () => {
  const two: EditorView = { ...view, blocks: view.blocks.map((b) => (b.boxStarts === undefined ? b : { ...b, style: inColumns(2) })) };

  it('says so at its edge', () => {
    const { box, editor, onPlace, onThing } = open(two);
    expect(box.querySelector('.q-edge-label')?.textContent).toBe('In two columns');
    expect(box.querySelector('.q-edge')?.getAttribute('aria-label')).toBe('What follows is in two columns');
    act(() => editor.reveal(at('A coat')));
    expect(onPlace).toHaveBeenLastCalledWith(expect.objectContaining({ box: undefined, kept: false, columns: 2 }));
    act(() => editor.reveal(at('#note[')));
    expect(onThing).toHaveBeenLastCalledWith('In two columns');
  });

  it('changes how many there are, and goes back to one', async () => {
    const { edits, editor } = open(two);
    act(() => editor.reveal(at('A coat')));
    await act(() => editor.putInColumns(2));
    expect(edits).toEqual([]);
    await act(() => editor.putInColumns(3));
    expect(edits.pop()).toEqual({ op: 'setParagraphStyle', block: starts, style: 'columns(3)', around: true });
    await act(() => editor.putInColumns(0));
    expect(edits.pop()).toEqual({ op: 'setParagraphStyle', block: starts, style: null, around: true });
  });

  it('takes the whole of a list', async () => {
    const { edits, editor } = open();
    act(() => editor.reveal(at('A coat')));
    await act(() => editor.putInColumns(0));
    expect(edits).toEqual([]);
    await act(() => editor.putInColumns(2));
    const [edit] = edits as { block: number; last: number }[];
    expect(edit).toMatchObject({ op: 'setParagraphStyle', style: 'columns(2)', around: true });
    expect(edit!.last).toBeGreaterThan(edit!.block);
  });
});
