// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import axe from 'axe-core';
import { EditorView as PMView } from 'prosemirror-view';
import { createRef } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import type { Edit, EditorView } from './model.ts';
import sample from './sample-view.json';

afterEach(() => vi.restoreAllMocks());

const view = sample as EditorView;
/** The byte offset of `piece` in the sample's source. */
const at = (piece: string) => new TextEncoder().encode(view.source.slice(0, view.source.indexOf(piece))).length;

/** Draws the pane with a shell that records each edit and answers `answer`. */
/** Every place in `v` after `by` more letters. */
const moved = <T,>(v: T, by = 3): T => (Array.isArray(v) ? v.map((x) => moved(x, by)) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, (k === 'start' || k === 'end') && typeof x === 'number' ? x + by : moved(x, by)])) : v) as T;

function setup(answer: (edit: Edit) => Promise<EditorView> = async () => view) {
  const edits: Edit[] = [];
  const send = vi.fn(async (edit: Edit) => {
    edits.push(edit);
    return answer(edit);
  });
  const onView = vi.fn();
  const onRefused = vi.fn();
  const onCaret = vi.fn();
  const onPlace = vi.fn();
  const onThing = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  const utils = render(<VisualEditor ref={ref} file="main.typ" view={view} send={send} onView={onView} onRefused={onRefused} onCaret={onCaret} onPlace={onPlace} onThing={onThing} />);
  const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
  return { ...utils, edits, send, onView, onRefused, onCaret, onPlace, onThing, ref, box };
}

describe('the visual editor', () => {
  it('shows text, headings, lists and chips for the Typst it leaves alone', () => {
    const { box } = setup();
    expect(box.querySelector('h1')?.textContent).toBe('Café notes intro');
    expect(box.querySelector('strong')?.textContent).toBe('bold');
    expect(box.querySelector('em')?.textContent).toBe('soft');
    expect([...box.querySelectorAll('.q-chip')].map((c) => c.textContent)).toEqual(['intro', 'Café notes', '$x^2$', '1', 'Page settings: margin: 1cm', 'mystery']);
    expect(box.querySelector('figcaption')?.textContent).toBe('A small dot');
    expect(box.querySelectorAll('.q-cell')).toHaveLength(6);
    expect(box.querySelectorAll('.q-bullet')).toHaveLength(2);
    expect(box.querySelectorAll('.q-enum')).toHaveLength(2);
  });

  it('sends Enter as a split at the source offset and shows the answer', async () => {
    const { ref, box, edits, onView, onCaret, onPlace } = setup();
    // Byte 31 is between "bo" and "ld" in "*bold*".
    act(() => ref.current!.reveal(31));
    expect(onCaret).toHaveBeenLastCalledWith(31);
    expect(onPlace).toHaveBeenLastCalledWith(expect.objectContaining({ index: 2, kind: { type: "paragraph" }, role: "block" }));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(onView).toHaveBeenCalledWith(view));
    expect(edits).toEqual([{ op: 'splitBlock', at: 31 }]);
  });

  it('makes a heading with Ctrl+Alt+2 and a paragraph with Ctrl+Alt+0 (issue #237)', async () => {
    const { ref, box, edits } = setup();
    act(() => ref.current!.reveal(31));
    fireEvent.keyDown(box, { key: '2', code: 'Digit2', ctrlKey: true, altKey: true });
    fireEvent.keyDown(box, { key: '0', code: 'Digit0', ctrlKey: true, altKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'setBlockKind', block: 2, kind: { type: 'heading', level: 2 }, at: 31 }, { op: 'setBlockKind', block: 2, kind: { type: 'paragraph' }, at: 31 }]));
  });

  it('sends Shift+Enter as a new line in the same paragraph (issue #232)', async () => {
    const { ref, box, edits } = setup();
    act(() => ref.current!.reveal(31));
    fireEvent.keyDown(box, { key: 'Enter', shiftKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'breakLine', at: 31 }]));
  });

  it('runs edits one after another, each against the answer before it', async () => {
    let release: () => void = () => {};
    const { ref, box, edits } = setup(
      (edit) =>
        new Promise((resolve) => {
          if (edit.op === 'splitBlock') release = () => resolve(view);
          else resolve(view);
        }),
    );
    act(() => ref.current!.reveal(31));
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toHaveLength(1));
    release();
    await waitFor(() => expect(edits).toHaveLength(2));
    expect(edits[1]).toEqual({ op: 'deleteRange', from: 30, to: 31 });
  });

  it('takes an item out of its list with Backspace at its start (issue #174)', async () => {
    const { ref, box, edits } = setup();
    // Byte 117 is the start of "second", the second numbered item.
    act(() => ref.current!.reveal(117));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toEqual([{ op: 'setBlockKind', block: 10, kind: { type: 'paragraph' } }]));
  });

  it('joins a paragraph to the one before with Backspace at its start', async () => {
    const edits: Edit[] = [];
    const text = (from: number, words: string) => ({ type: 'text' as const, text: words, range: { start: from, end: from + words.length }, exact: true, marks: [] });
    const paragraph = (index: number, from: number, words: string) => ({ index, kind: { type: 'paragraph' as const }, range: { start: from, end: from + words.length }, depth: 0, inlines: [text(from, words)] });
    const two: EditorView = { source: 'One.\n\nTwo.\n', blocks: [paragraph(0, 0, 'One.'), { index: 1, kind: { type: 'break' }, range: { start: 4, end: 6 }, depth: 0, inlines: [] }, paragraph(2, 6, 'Two.')] };
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={two} send={async (e) => (edits.push(e), two)} onView={() => {}} onRefused={() => {}} />);
    act(() => ref.current!.reveal(6));
    fireEvent.keyDown(screen.getByRole('textbox'), { key: 'Backspace' });
    await waitFor(() => expect(edits).toEqual([{ op: 'joinWithNext', block: 0 }]));
  });

  it('does nothing, and says nothing, for Delete at the very end', async () => {
    const edits: Edit[] = [];
    const refused = vi.fn();
    const one: EditorView = { source: 'One.', blocks: [{ index: 0, kind: { type: 'paragraph' }, range: { start: 0, end: 4 }, depth: 0, inlines: [{ type: 'text', text: 'One.', range: { start: 0, end: 4 }, exact: true, marks: [] }] }] };
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={one} send={async (e) => (edits.push(e), one)} onView={() => {}} onRefused={refused} />);
    act(() => ref.current!.reveal(4));
    fireEvent.keyDown(screen.getByRole('textbox'), { key: 'Delete' });
    fireEvent.keyDown(screen.getByRole('textbox'), { key: 'Enter' });
    // The one edit is Enter's.
    await waitFor(() => expect(edits).toEqual([{ op: 'splitBlock', at: 4 }]));
    expect(refused).not.toHaveBeenCalled();
  });

  it('brings an empty nested item out a level with Enter', async () => {
    const edits: Edit[] = [];
    const nested: EditorView = { source: '  - \n', blocks: [{ index: 0, kind: { type: 'list_item' }, range: { start: 2, end: 4 }, depth: 1, inlines: [] }] };
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={nested} send={async (e) => (edits.push(e), nested)} onView={() => {}} onRefused={() => {}} />);
    act(() => ref.current!.reveal(4));
    fireEvent.keyDown(screen.getByRole('textbox'), { key: 'Enter' });
    await waitFor(() => expect(edits).toEqual([{ op: 'outdentItem', block: 0 }]));
  });

  it('keeps the cursor on its words when an item moves in or out', async () => {
    const item = (from: number, depth: number) => ({ index: 0, kind: { type: 'list_item' as const }, range: { start: from, end: from + 5 }, depth, inlines: [{ type: 'text' as const, text: 'Two', range: { start: from + 2, end: from + 5 }, exact: true, marks: [] }] });
    const nested: EditorView = { source: '  - Two\n', blocks: [item(2, 1)] };
    const out: EditorView = { source: '- Two\n', blocks: [item(0, 0)] };
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={nested} send={async () => out} onView={() => {}} onRefused={() => {}} />);
    act(() => ref.current!.reveal(5));
    fireEvent.keyDown(screen.getByRole('textbox'), { key: 'Tab', shiftKey: true });
    await waitFor(() => expect(document.querySelector('[data-depth="0"]')).toBeTruthy());
    expect(ref.current!.selection()).toMatchObject({ from: 3, to: 3 });
  });

  it('scrolls to a match that is out of view, though the find bar has the keyboard (issue #204)', () => {
    const { ref, box } = setup();
    const scroller = box.parentElement!;
    const area = (top: number, height: number) => ({ top, bottom: top + height, height, left: 0, right: 0, width: 0, x: 0, y: top, toJSON: () => ({}) });
    let top = 900;
    const spy = vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
      return this === scroller ? area(100, 300) : area(top, 20);
    });
    try {
      act(() => void ref.current!.find('soft', false, 0));
      expect(scroller.scrollTop).toBe(700);
      top = 150;
      act(() => void ref.current!.find('soft', false, 0));
      expect(scroller.scrollTop).toBe(700);
    } finally {
      spy.mockRestore();
    }
  });

  it('brings a nested item out a level with Backspace at its start (issue #174)', async () => {
    const { ref, box, edits } = setup();
    act(() => ref.current!.reveal(103));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toEqual([{ op: 'outdentItem', block: 6 }]));
  });

  it('knows Shift+Tab when WebKit on Linux does not name the key (issue #171)', async () => {
    const { ref, box, edits } = setup();
    act(() => ref.current!.reveal(103));
    fireEvent.keyDown(box, { key: 'Unidentified', code: 'Tab', shiftKey: true });
    await waitFor(() => expect(edits).toHaveLength(1));
    expect(edits[0]).toMatchObject({ op: 'outdentItem' });
  });

  it('indents a list item with Tab and leaves it alone where a paragraph starts', async () => {
    const { ref, box, edits } = setup();
    act(() => ref.current!.reveal(96));
    fireEvent.keyDown(box, { key: 'Tab' });
    await waitFor(() => expect(edits).toEqual([{ op: 'indentItem', block: 4 }]));
    act(() => ref.current!.reveal(23));
    expect(fireEvent.keyDown(box, { key: 'Tab' })).toBe(true);
  });

  it('lines up what follows with Tab after words, and Escape then Tab goes on (issue #437)', async () => {
    const edits: Edit[] = [];
    const onTabOut = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={view} send={async (e) => (edits.push(e), view)} onView={() => {}} onRefused={() => {}} onTabOut={onTabOut} />);
    const box = screen.getByRole('textbox');
    // Before its first word there is nothing to line up.
    act(() => ref.current!.reveal(23));
    expect(fireEvent.keyDown(box, { key: 'Tab' })).toBe(true);
    act(() => ref.current!.reveal(31));
    expect(fireEvent.keyDown(box, { key: 'Tab' })).toBe(false);
    await waitFor(() => expect(edits).toEqual([{ op: 'insertTab', at: 31 }]));
    fireEvent.keyDown(box, { key: 'Escape' });
    expect(fireEvent.keyDown(box, { key: 'Tab' })).toBe(true);
    fireEvent.keyDown(box, { key: 'Tab', shiftKey: true });
    expect(onTabOut.mock.calls).toEqual([[false], [false], [true]]);
    expect(edits).toHaveLength(1);
  });

  it('says what the cursor is on when it is not writing (issue #173)', () => {
    const { ref, onThing } = setup();
    act(() => ref.current!.reveal(at('[Ann]') + 2));
    expect(onThing).toHaveBeenLastCalledWith('Table');
    act(() => ref.current!.reveal(at('[A *small') + 1));
    expect(onThing).toHaveBeenLastCalledWith('Caption');
  });

  it('changes the kind of the block the cursor is in', async () => {
    const { ref, edits } = setup();
    act(() => ref.current!.reveal(5));
    act(() => ref.current!.setKind({ type: 'heading', level: 2 }));
    await waitFor(() => expect(edits).toEqual([{ op: 'setBlockKind', block: 0, kind: { type: 'heading', level: 2 }, at: 5 }]));
  });

  it('passes on why the shell refused an edit and keeps what was shown', async () => {
    const { ref, box, onRefused, onView } = setup(async () => {
      throw new Error('That part is Typst the visual editor leaves alone.');
    });
    act(() => ref.current!.reveal(31));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(onRefused).toHaveBeenCalledWith('That part is Typst the visual editor leaves alone.'));
    expect(onView).not.toHaveBeenCalled();
    expect(box.querySelector('h1')?.textContent).toBe('Café notes intro');
  });

  it('sends letters that wait for an edit together, and keeps the rest apart (issue #238)', async () => {
    let release: () => void = () => {};
    const { ref, box, edits } = setup((edit) => new Promise((resolve) => (edit.op === 'splitBlock' ? (release = () => resolve(view)) : resolve(view))));
    // ProseMirror reads typed letters from the page, which jsdom does not write in.
    let pane: PMView | undefined;
    const update = PMView.prototype.updateState;
    vi.spyOn(PMView.prototype, 'updateState').mockImplementation(function (this: PMView, state) {
      pane = this;
      update.call(this, state);
    });
    act(() => ref.current!.reveal(31));
    const type = (text: string) => [...text].forEach((c) => pane!.someProp('handleTextInput', (f) => f(pane!, 0, 0, c, () => pane!.state.tr)));
    fireEvent.keyDown(box, { key: 'Enter' });
    type('one 2 (b');
    for (let n = 0; n < 3; n++) fireEvent.keyDown(box, { key: 'Backspace' });
    type('c');
    await waitFor(() => expect(edits).toHaveLength(1));
    release();
    await waitFor(() => expect(edits).toHaveLength(7));
    expect(edits.map((e) => ('text' in e ? e.text : e.op))).toEqual(['splitBlock', 'one 2', ' ', '(', 'b', 'deleteRange', 'c']);
    // All three presses, as one.
    expect(edits[5]).toMatchObject({ op: 'deleteRange', to: 31 });
  });

  it('gives each waiting Backspace its turn, past the start of a paragraph too (issue #238)', async () => {
    let release: () => void = () => {};
    const { ref, box, edits } = setup((edit) => new Promise((resolve) => (edit.op === 'splitBlock' ? (release = () => resolve(view)) : resolve({ ...view, caret: edit.op === 'deleteRange' ? edit.from : at('Some') }))));
    const start = at('Some');
    act(() => ref.current!.reveal(start + 2));
    fireEvent.keyDown(box, { key: 'Enter' });
    for (let n = 0; n < 4; n++) fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toHaveLength(1));
    release();
    await waitFor(() => expect(edits).toHaveLength(4));
    // Two letters, then one press for each of the rest.
    expect(edits[1]).toEqual({ op: 'deleteRange', from: start, to: start + 2, pressed: true });
    expect(edits.slice(2).map((e) => e.op)).toEqual(['joinWithNext', 'joinWithNext']);
  });

  it('undoes and redoes through the shell', async () => {
    const { box, edits } = setup();
    fireEvent.keyDown(box, { key: 'z', ctrlKey: true });
    fireEvent.keyDown(box, { key: 'z', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'undo' }, { op: 'redo' }]));
  });

  it('moves between table cells with Tab, and Enter is a new line in one (issue #18)', async () => {
    const { ref, box, edits, onPlace } = setup();
    act(() => ref.current!.reveal(at('[Ann]') + 2));
    expect(onPlace).toHaveBeenLastCalledWith(expect.objectContaining({ role: 'cell', cell: expect.objectContaining({ row: 1, column: 0, columns: 2 }) }));
    expect(fireEvent.keyDown(box, { key: 'Enter' })).toBe(false);
    fireEvent.keyDown(box, { key: 'Tab' });
    await waitFor(() => expect(onPlace).toHaveBeenLastCalledWith(expect.objectContaining({ role: 'cell', cell: expect.objectContaining({ row: 1, column: 1 }) })));
    fireEvent.keyDown(box, { key: 'Tab', shiftKey: true });
    await waitFor(() => expect(onPlace).toHaveBeenLastCalledWith(expect.objectContaining({ cell: expect.objectContaining({ column: 0 }) })));
    expect(edits).toEqual([{ op: 'returnInCell', at: at('[Ann]') + 2 }]);
  });

  it('adds a row with Tab in the last cell, and leaves a table before its first (issue #236)', async () => {
    const { ref, box, edits } = setup();
    act(() => ref.current!.reveal(at('[Name]') + 1));
    expect(fireEvent.keyDown(box, { key: 'Tab', shiftKey: true })).toBe(true);
    act(() => ref.current!.reveal(at('[Bo]') + 1));
    expect(fireEvent.keyDown(box, { key: 'Tab' })).toBe(false);
    await waitFor(() => expect(edits).toEqual([expect.objectContaining({ op: 'changeTable', row: 2, change: 'rowBelow' })]));
  });

  it('types into a caption between its brackets', async () => {
    const { ref, box, edits } = setup();
    act(() => ref.current!.reveal(at('[A *small') + 1));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await new Promise((r) => setTimeout(r, 10));
    // Backspace at the start of a caption has nothing to join.
    expect(edits).toEqual([]);
  });

  it('goes on writing after a captioned picture or a table that ends the document (issue #178)', async () => {
    /** The sample, ending at its picture (block 12) or its table (block 14). */
    const endingAt = (block: number): EditorView => {
      const end = view.blocks[block]!.range.end;
      return { ...view, blocks: view.blocks.slice(0, block + 1), source: new TextDecoder().decode(new TextEncoder().encode(view.source).slice(0, end)) };
    };
    const open = (v: EditorView) => {
      const ref = createRef<VisualEditorHandle>();
      const send = vi.fn(async () => v);
      const onRefused = vi.fn();
      const { unmount } = render(<VisualEditor ref={ref} file="main.typ" view={v} send={send} onView={() => {}} onRefused={onRefused} />);
      const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
      box.lastElementChild!.getBoundingClientRect = () => ({ bottom: 300 }) as DOMRect;
      return { ref, send, onRefused, unmount, box };
    };
    const settle = () => new Promise((r) => setTimeout(r, 10));

    const picture = open(endingAt(12));
    const caption = at('dot]) <dot>') + 3;
    act(() => picture.ref.current!.reveal(caption));
    fireEvent.keyDown(picture.box, { key: 'Enter' });
    await waitFor(() => expect(picture.send).toHaveBeenCalledTimes(1));
    fireEvent.keyDown(picture.box, { key: 'ArrowDown' });
    await waitFor(() => expect(picture.send).toHaveBeenCalledTimes(2));
    // The empty page below it, but not the caption itself.
    fireEvent.click(picture.box, { clientY: 400 });
    await waitFor(() => expect(picture.send).toHaveBeenCalledTimes(3));
    fireEvent.click(picture.box, { clientY: 200 });
    // Up the page the arrow only moves the cursor.
    act(() => picture.ref.current!.reveal(at('one')));
    fireEvent.keyDown(picture.box, { key: 'ArrowDown' });
    await settle();
    expect(picture.send.mock.calls).toEqual([[{ op: 'startAfter', block: 12 }], [{ op: 'startAfter', block: 12 }], [{ op: 'startAfter', block: 12 }]]);
    picture.unmount();

    const table = open(endingAt(14));
    act(() => table.ref.current!.reveal(at('[Ann]') + 1));
    fireEvent.keyDown(table.box, { key: 'ArrowDown' });
    await settle();
    expect(table.send).not.toHaveBeenCalled();
    act(() => table.ref.current!.reveal(at('[Bo]') + 1));
    fireEvent.keyDown(table.box, { key: 'ArrowDown' });
    await waitFor(() => expect(table.send).toHaveBeenCalledWith({ op: 'startAfter', block: 14 }));
    table.unmount();

    // With writing under it already, a click goes there as ever.
    const whole = open(view);
    fireEvent.click(whole.box, { clientY: 400 });
    await settle();
    expect(whole.send).not.toHaveBeenCalled();
  });

  it('asks for alt text from the picture card, by click or by Enter (issue #18)', async () => {
    const onAlt = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onAlt={onAlt} />);
    const button = screen.getByRole('button', { name: 'Add alt text: a.png' });
    expect(screen.getByText(/No alt text/)).toBeTruthy();
    fireEvent.click(button);
    const picture = { call: { start: at('image('), end: at(', caption') }, path: 'a.png', alt: null, look: { width: null, stands: 'middle', fixed: true } };
    expect(onAlt).toHaveBeenCalledWith(picture);
    fireEvent.click(screen.getByRole('button', { name: 'Size: a.png' }));
    expect(onAlt).toHaveBeenLastCalledWith(picture, 'size');
  });

  it('keeps its place when the focus comes back from a dialog, whatever the browser does', async () => {
    const { ref, box } = setup();
    const place = at('#mystery');
    act(() => ref.current!.reveal(place));
    const was = getSelection()!;
    const had = [was.anchorNode?.textContent, was.anchorNode?.childNodes[was.anchorOffset]?.textContent ?? was.anchorOffset];
    const field = document.body.appendChild(document.createElement('input'));
    field.focus();
    // As a dialog gives it back in WebKit: the cursor goes to the top.
    box.focus();
    getSelection()!.collapse(box.querySelector('h1, h2, p')!.firstChild, 0);
    // Put right before the browser tells anyone, which is a task later.
    await Promise.resolve();
    const { anchorNode, anchorOffset } = getSelection()!;
    expect([anchorNode?.textContent, anchorNode?.childNodes[anchorOffset]?.textContent ?? anchorOffset]).toEqual(had);
    expect(ref.current!.selection()).toMatchObject({ from: place, to: place });
    field.remove();
  });

  it('keeps the cursor on its words when the text changes outside it', () => {
    const { ref, rerender, send, onView, onRefused } = setup();
    const place = at('#mystery');
    act(() => ref.current!.reveal(place));
    // The same document, with more before those words.
    const more = '// Added above.\n';
    const shift = <T,>(v: T): T => (Array.isArray(v) ? v.map(shift) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, (k === 'start' || k === 'end') && typeof x === 'number' ? x + more.length : shift(x)])) : v) as T;
    rerender(<VisualEditor ref={ref} file="main.typ" view={{ ...shift(view), source: more + view.source }} send={send} onView={onView} onRefused={onRefused} />);
    expect(ref.current!.selection()).toMatchObject({ from: place + more.length, to: place + more.length });
  });

  it('is not put back by its own answer coming round late, as in fast typing (issue #231)', async () => {
    const { ref, rerender, send, onView, onRefused } = setup((edit) => {
      const n = 'at' in edit ? (edit.at ?? 0) : 0;
      return Promise.resolve({ ...view, source: `${view.source}${'x'.repeat(n - 30)}`, caret: n + 1 });
    });
    const shows = (v: EditorView) => rerender(<VisualEditor ref={ref} file="main.typ" view={v} send={send} onView={onView} onRefused={onRefused} />);
    await act(async () => {
      await ref.current!.apply({ op: 'insertText', at: 31, text: 'a' });
      await ref.current!.apply({ op: 'insertText', at: 32, text: 'b' });
    });
    const [first, second] = onView.mock.calls.map(([v]) => v as EditorView);
    shows(first!);
    expect(ref.current!.source()).toBe(second!.source);
    expect(ref.current!.selection()).toMatchObject({ from: 33 });
    // One from outside is drawn, and so is going back to this one after it.
    shows({ ...view, source: `${view.source}// Outside.` });
    expect(ref.current!.source()).toContain('Outside');
    shows(second!);
    expect(ref.current!.source()).toBe(second!.source);
  });

  it('leaves what looks the same where it is on the page (issue #238)', () => {
    const { ref, box, rerender, send, onView, onRefused } = setup();
    const blocks = [...box.querySelectorAll('.q-block, .q-cell')];
    const chips = box.querySelectorAll('.q-chip').length;
    rerender(<VisualEditor ref={ref} file="main.typ" view={{ ...moved(view), source: `// ${view.source}` }} send={send} onView={onView} onRefused={onRefused} />);
    expect([...box.querySelectorAll('.q-block, .q-cell')].map((b, i) => b === blocks[i])).toEqual(blocks.map(() => true));
    expect(box.querySelectorAll('.q-chip')).toHaveLength(chips);
    // A place found on the page is the new one.
    act(() => ref.current!.reveal(at('#mystery') + 3));
    expect(ref.current!.selection()).toMatchObject({ from: at('#mystery') + 3 });
  });

  it('goes a paragraph at a time with Ctrl and Up or Down, and selects with Shift', () => {
    const { ref, box, edits } = setup();
    let pane: PMView | undefined;
    const update = PMView.prototype.updateState;
    vi.spyOn(PMView.prototype, 'updateState').mockImplementation(function (this: PMView, state) {
      pane = this;
      update.call(this, state);
    });
    const first = box.querySelector('p.q-block:not(.q-item)')!.textContent;
    const chosen = () => getSelection()!.toString();
    const arrow = (key: string, shiftKey = false) => fireEvent.keyDown(box, { key, ctrlKey: true, shiftKey });
    act(() => box.focus());
    const spans = view.blocks.filter((b) => b.kind.type === 'paragraph').map((b) => b.range.start);
    act(() => ref.current!.reveal(spans[0]! + 5));
    arrow('ArrowUp');
    expect(ref.current!.selection()).toMatchObject({ from: spans[0], to: spans[0] });
    arrow('ArrowDown', true);
    expect(chosen().trim()).toBe(first.trim());
    arrow('ArrowDown', true);
    expect(chosen().trim().length).toBeGreaterThan(first.trim().length);
    arrow('ArrowUp', true);
    expect(chosen().trim()).toBe(first.trim());
    // What is typed over it does not join the next.
    const block = view.blocks.find((b) => b.range.start === spans[0])!;
    act(() => void pane!.someProp('handleTextInput', (f) => f(pane!, 0, 0, 'x', () => pane!.state.tr)));
    return waitFor(() => expect(edits.slice(0, 2)).toEqual([{ op: 'deleteRange', from: block.range.start, to: block.range.end, then: true }, { op: 'insertText', at: block.range.start, text: 'x' }]));
  });

  it('colours only what is chosen where that starts with a chip (issue #576)', () => {
    const { box } = setup();
    const chip = () => box.querySelector('p .q-chip-footnote, p .q-chip-ref')!;
    const choose = (n: number) =>
      act(() => {
        box.focus();
        const at = [...chip().parentNode!.childNodes].indexOf(chip() as ChildNode);
        getSelection()!.setBaseAndExtent(chip().parentNode!, at, chip().parentNode!, at + n);
        document.dispatchEvent(new Event('selectionchange'));
      });
    const after = chip().nextSibling!.textContent;
    choose(2);
    expect(chip().closest('p')!.classList).toContain('q-chip-first');
    expect([...box.querySelectorAll('.q-chosen:not(.q-chip)')].map((e) => e.textContent).join('')).toBe(after);
    choose(0);
    expect(box.querySelector('.q-chip-first, .q-chosen')).toBeNull();
  });

  it('moves all the items that are selected a level with Tab', async () => {
    const { box, edits } = setup();
    const words = [...box.querySelectorAll('.q-item')];
    act(() => {
      box.focus();
      getSelection()!.setBaseAndExtent(words[0]!, 0, words[1]!, words[1]!.childNodes.length);
      document.dispatchEvent(new Event('selectionchange'));
    });
    fireEvent.keyDown(box, { key: 'Tab' });
    fireEvent.keyDown(box, { key: 'Tab', shiftKey: true });
    const items = view.blocks.filter((b) => b.kind.type.endsWith('_item')).slice(0, 2);
    const both = { op: 'shiftItems', first: items[0]!.index, last: items[1]!.index };
    await waitFor(() => expect(edits).toMatchObject([{ ...both, inwards: true }, { ...both, inwards: false }]));
  });

  it('makes all the paragraphs that are selected a list, not only the last', async () => {
    const { ref, box, edits } = setup();
    const words = [...box.querySelectorAll('p.q-block:not(.q-item)')].slice(0, 2);
    act(() => {
      box.focus();
      getSelection()!.setBaseAndExtent(words[0]!, 0, words[1]!, words[1]!.childNodes.length);
      document.dispatchEvent(new Event('selectionchange'));
    });
    const { from, to } = ref.current!.selection()!;
    act(() => ref.current!.setKind({ type: 'listItem' }));
    const inside = view.blocks.filter((b) => b.range.end > from && b.range.start < to && b.kind.type !== 'break').map((b) => b.index);
    await waitFor(() => expect(edits).toEqual([{ op: 'setBlockKinds', first: inside[0], last: inside.at(-1), kind: { type: 'listItem' }, from, to }]));
  });

  it('draws only the block that looks different, not all that follows it', () => {
    const { ref, box, rerender, send, onView, onRefused } = setup();
    const drawn = () => [...box.querySelectorAll('.q-block')];
    const shows = (blocks: EditorView['blocks']) => rerender(<VisualEditor ref={ref} file="main.typ" view={{ ...moved({ ...view, blocks }, 2 + view.blocks.length - blocks.length), source: `${'/'.repeat(2 + view.blocks.length - blocks.length)}${view.source}` }} send={send} onView={onView} onRefused={onRefused} />);
    const first = view.blocks.findIndex((b) => b.kind.type === 'heading');
    const before = drawn();
    shows(view.blocks.map((b, i) => (i === first && b.kind.type === 'heading' ? { ...b, kind: { ...b.kind, level: 4 } } : b)));
    const after = drawn();
    expect(after).toHaveLength(before.length);
    expect(after.filter((b, i) => b !== before[i]).map((b) => b.tagName)).toEqual(['H4']);
    // One block fewer leaves the others alone too.
    shows(view.blocks.filter((_, i) => i !== first));
    expect(drawn()).toEqual(after.filter((b) => b.tagName !== 'H4'));
    expect(drawn().every((b) => after.includes(b))).toBe(true);
  });

  it('queues edits from the toolbar like any other', async () => {
    const { ref, edits } = setup();
    act(() => {
      void ref.current!.apply({ op: 'changeTable', from: 1, to: 2, row: 1, column: 0, change: 'rowBelow' });
    });
    await waitFor(() => expect(edits).toEqual([{ op: 'changeTable', from: 1, to: 2, row: 1, column: 0, change: 'rowBelow' }]));
  });

  it('opens locked Typst in the drawer from the keyboard (issue #15)', async () => {
    const onLocked = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onLocked={onLocked} />);
    const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
    for (const n of [...box.querySelectorAll('.q-fixed'), ...[...box.querySelectorAll('.q-chip')].filter((c) => c.textContent === 'mystery')]) {
      expect(n.getAttribute('title')).toBe('Typst the visual editor leaves alone. Click to edit it.');
    }
    // The arrow key selects the chip after the cursor; Enter opens it.
    act(() => ref.current!.reveal(at('#mystery')));
    fireEvent.keyDown(box, { key: 'ArrowRight', keyCode: 39 });
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onLocked).toHaveBeenCalledWith({ start: at('#mystery'), end: at(' here.') });
  });

  it('opens a call in the drawer, as its tooltip says', () => {
    const onLocked = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    const range = { start: at('#mystery'), end: at(' here.') };
    const blocks = view.blocks.map((b) => ({ ...b, inlines: b.inlines.map((i) => (i.range.start === range.start ? { type: 'call' as const, name: 'h', args: [], range, marks: [] } : i)) }));
    render(<VisualEditor ref={ref} file="main.typ" view={{ ...view, blocks }} send={async () => view} onView={() => {}} onRefused={() => {}} onLocked={onLocked} />);
    const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
    const chip = [...box.querySelectorAll('.q-chip')].find((c) => c.textContent === 'h');
    expect(chip?.getAttribute('title')).toContain('Click to edit it.');
    act(() => ref.current!.reveal(range.start));
    fireEvent.keyDown(box, { key: 'ArrowRight', keyCode: 39 });
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onLocked).toHaveBeenCalledWith(range);
  });

  it('has no axe violations', async () => {
    const { container } = setup();
    const result = await axe.run(container, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations).toEqual([]);
  });

  it('asks for a footnote, cross-reference or link from the keyboard (issue #19)', () => {
    const onAsk = vi.fn();
    render(<VisualEditor file="other.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onAsk={onAsk} />);
    const box = screen.getByRole('textbox', { name: 'Visual editor for other.typ' });
    fireEvent.keyDown(box, { key: 'f', code: 'KeyF', ctrlKey: true, altKey: true });
    fireEvent.keyDown(box, { key: '®', code: 'KeyR', metaKey: true, altKey: true });
    fireEvent.keyDown(box, { key: 'l', code: 'KeyL', ctrlKey: true, altKey: true });
    expect(onAsk.mock.calls).toEqual([['footnote'], ['reference'], ['link']]);
  });

  describe('input methods, dead keys and autocorrect (issue #84)', () => {
    const at = (piece: string) => new TextEncoder().encode(view.source.slice(0, view.source.indexOf(piece))).length;

    it('sends a composed word once, where composition began', async () => {
      const { ref, box, edits } = setup();
      act(() => ref.current!.reveal(31));
      fireEvent.compositionStart(box, { data: '' });
      fireEvent.compositionUpdate(box, { data: 'に' });
      // Chromium and WebKit send keyCode 229 for keys the input method takes.
      fireEvent.keyDown(box, { key: 'Enter', keyCode: 229, isComposing: true });
      fireEvent.keyDown(box, { key: 'Backspace', keyCode: 229, isComposing: true });
      expect(edits).toEqual([]);
      fireEvent.compositionEnd(box, { data: '日本' });
      await waitFor(() => expect(edits).toEqual([{ op: 'insertText', at: 31, text: '日本' }]));
    });

    it('sends nothing for a cancelled composition and redraws what the shell holds', async () => {
      const { ref, box, edits, send } = setup();
      act(() => ref.current!.reveal(31));
      fireEvent.compositionStart(box, { data: '' });
      fireEvent.compositionEnd(box, { data: '' });
      await new Promise((r) => setTimeout(r, 20));
      expect(edits).toEqual([]);
      expect(send).not.toHaveBeenCalled();
      expect(box.querySelector('strong')?.textContent).toBe('bold');
    });

    it('turns a dead key accent into one typed character', async () => {
      const { ref, box, edits } = setup();
      act(() => ref.current!.reveal(31));
      fireEvent.keyDown(box, { key: 'Dead', keyCode: 229 });
      fireEvent.compositionStart(box, { data: '' });
      fireEvent.compositionUpdate(box, { data: '´' });
      fireEvent.compositionEnd(box, { data: 'é' });
      await waitFor(() => expect(edits).toEqual([{ op: 'insertText', at: 31, text: 'é' }]));
    });

    it('takes a letter before the browser puts it in the page (issue #526)', async () => {
      const { ref, box, edits } = setup();
      act(() => ref.current!.reveal(31));
      const typed = (data: string | null, from: number, to: number, more: InputEventInit = {}) => {
        const { anchorNode: startContainer, anchorOffset } = getSelection()!;
        const event = new InputEvent('beforeinput', { inputType: 'insertText', data, bubbles: true, cancelable: true, ...more });
        Object.defineProperty(event, 'getTargetRanges', { value: () => [{ startContainer, startOffset: anchorOffset + from, endContainer: startContainer, endOffset: anchorOffset + to }] });
        fireEvent(box, event);
        return event.defaultPrevented;
      };
      // One in place of the letter before, as for an accent, or of a word that
      // is still being composed is the browser's to put in.
      expect([typed('é', -1, 0), typed('n', 0, 0, { isComposing: true }), typed(null, 0, 0)]).toEqual([false, false, false]);
      expect(typed('x', 0, 0)).toBe(true);
      await waitFor(() => expect(edits).toEqual([{ op: 'insertText', at: 31, text: 'x' }]));
    });

    it('replaces a word that autocorrect or dictation changes', async () => {
      const { box, edits } = setup();
      const word = [...box.querySelectorAll('em')].find((e) => e.textContent === 'soft')!.firstChild!;
      const event = new InputEvent('beforeinput', { inputType: 'insertReplacementText', data: 'gentle', bubbles: true, cancelable: true });
      Object.defineProperty(event, 'getTargetRanges', { value: () => [{ startContainer: word, startOffset: 0, endContainer: word, endOffset: 4 }] });
      fireEvent(box, event);
      expect(event.defaultPrevented).toBe(true);
      const from = at('soft');
      await waitFor(() => expect(edits).toEqual([{ op: 'replaceText', from, to: from + 4, text: 'gentle' }]));
    });
  });
});
