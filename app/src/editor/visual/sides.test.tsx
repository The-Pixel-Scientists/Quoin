// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Paragraphs in the middle or on the right (issue #226). sides-view.json is
// what the shell's mapper answers.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { runEditCommand } from '../../shell/editCommands.ts';
import middle from './middle-view.json';
import { build } from './model.ts';
import type { Edit, EditorView, HeadingSides } from './model.ts';
import sample from './sample-view.json';
import sides from './sides-view.json';
import styles from './styles-view.json';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const view = sides as EditorView;
const at = (words: string) => view.source.indexOf(words);
const blockOf = (words: string) => view.blocks.find((b) => b.range.start <= at(words) && at(words) < b.range.end)!.index;

function open(view = sides as EditorView, headingSides?: HeadingSides) {
  const edits: Edit[] = [];
  const onRefused = vi.fn();
  const things: string[] = [];
  const ref = createRef<VisualEditorHandle>();
  render(
    <VisualEditor
      ref={ref}
      file="sides.typ"
      view={view}
      headingSides={headingSides}
      send={async (e) => {
        edits.push(e);
        return view;
      }}
      onView={() => {}}
      onRefused={onRefused}
      onThing={(t) => things.push(t)}
    />,
  );
  return { edits, onRefused, things, editor: ref.current!, box: screen.getByRole('textbox') };
}

describe('paragraphs in the middle or on the right (issue #226)', () => {
  it('draws them as paragraphs, and leaves an align that says more a frame', () => {
    const parts = build(view).blocks.filter((b) => b.role === 'part');
    expect(parts.map((b) => b.frame?.side)).toEqual(['center', 'center', 'right', undefined]);
    const { box } = open();
    expect([...box.querySelectorAll('.q-side-center .q-part')].map((p) => p.textContent)).toEqual(['For my mother.', 'And father.']);
  });

  it('takes only the paragraphs that are selected, not the one after them', async () => {
    const { edits, editor, box } = open();
    act(() => box.focus());
    act(() => editor.reveal(view.blocks[0]!.range.start));
    // To the start of the next paragraph, as Ctrl+Shift+Down and three clicks select.
    fireEvent.keyDown(box, { key: 'ArrowDown', ctrlKey: true, shiftKey: true });
    const { start, end } = view.blocks[0]!.range;
    act(() => void editor.toggleSide('center'));
    act(() => editor.toggleQuotation());
    const kept = { first: 0, last: 0, at: end, selected: [start, end] };
    await waitFor(() => expect(edits).toEqual([{ op: 'setSide', side: 'center', ...kept }, { op: 'setQuotation', on: true, ...kept }]));
  });

  it('takes all of the document, as Ctrl+A selects it (issue #473)', async () => {
    const whole = sample as EditorView;
    const { edits, editor, box } = open(whole);
    const all = () => (box.focus(), runEditCommand('select-all'));
    act(all);
    // Its lists and tables stay where they are.
    let stays: boolean | undefined;
    await act(async () => void (stays = await editor.toggleSide('center')));
    expect(stays).toBe(true);
    const ends = { first: whole.blocks[0]!.index, last: whole.blocks.at(-1)!.index };
    expect(edits).toEqual([{ op: 'setSide', side: 'center', ...ends, at: expect.any(Number), selected: expect.any(Array) }]);
    act(all);
    act(() => editor.toggleQuotation());
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'setQuotation', on: true, ...ends }));
    act(all);
    // The list of kinds says what the last of it is, and can be used.
    expect(editor.selection()?.place?.kind.type).toBe('paragraph');
  });

  it('puts a style on each paragraph that is selected, and leaves them selected (#435)', async () => {
    const styled = styles as EditorView;
    const { edits, editor, box } = open(styled);
    const { start } = styled.blocks[4]!.range;
    act(() => box.focus());
    act(() => editor.reveal(start));
    await act(async () => expect(await editor.setStyle('note')).toBeNull());
    fireEvent.keyDown(box, { key: 'ArrowDown', ctrlKey: true, shiftKey: true });
    fireEvent.keyDown(box, { key: 'ArrowDown', ctrlKey: true, shiftKey: true });
    await act(async () => expect(await editor.setStyle(null)).toBeNull());
    const end = styled.source.indexOf('.]') + 1;
    expect(edits).toEqual([
      { op: 'setParagraphStyle', block: 4, style: 'note' },
      { op: 'setParagraphStyle', block: 4, last: 6, style: null, selected: [start, end] },
    ]);
  });

  it('puts a list or what is selected in order, and makes a table of lines (issue #440)', async () => {
    const { edits, editor, box } = open();
    act(() => editor.reveal(at('mother')));
    act(() => editor.arrange('table'));
    const block = blockOf('mother');
    await waitFor(() => expect(edits).toEqual([{ op: 'linesToTable', first: block, last: block }]));
    const first = view.blocks[0]!;
    act(() => editor.reveal(first.range.start));
    act(() => box.focus());
    fireEvent.keyDown(box, { key: 'ArrowDown', ctrlKey: true, shiftKey: true });
    fireEvent.keyDown(box, { key: 'ArrowDown', ctrlKey: true, shiftKey: true });
    act(() => editor.arrange('down'));
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'putInOrder', first: first.index, last: block, down: true }));
  });

  it('sets a paragraph in the middle, on the other side, and back', async () => {
    const { edits, editor, things } = open();
    act(() => editor.reveal(at('it.')));
    act(() => void editor.toggleSide('center'));
    await waitFor(() => expect(edits).toEqual([{ op: 'setSide', first: 0, last: 0, side: 'center', at: at('it.') }]));
    act(() => editor.reveal(at('father')));
    expect(things.at(-1)).toBe('Centred');
    const block = blockOf('father');
    act(() => void editor.toggleSide('right'));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setSide', first: block, last: block, side: 'right', at: at('father') }));
    act(() => editor.reveal(at('father')));
    act(() => void editor.toggleSide('center'));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setSide', first: block, last: block, side: null, at: at('father') }));
  });

  it('goes on in the middle with Enter (issue #438)', async () => {
    const { edits, editor, box, onRefused } = open();
    act(() => editor.reveal(at('mother')));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'splitBlock', at: at('mother') }));
    act(() => editor.reveal(at('father.') + 7));
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'goOnSide', block: blockOf('father') }));
    act(() => editor.reveal(at('For')));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'setSide', side: null, at: at('For') }));
    expect(onRefused).not.toHaveBeenCalled();
  });

  it('lines up what follows a tab there too (issue #437)', async () => {
    const { edits, editor, box } = open();
    act(() => editor.reveal(at('mother')));
    expect(fireEvent.keyDown(box, { key: 'Tab' })).toBe(false);
    await waitFor(() => expect(edits).toEqual([{ op: 'insertTab', at: at('mother') }]));
  });

  it('leaves the middle with Enter on an empty line, and as a heading (issue #438)', async () => {
    const empty: EditorView = { source: '#align(center)[]\n', blocks: [{ index: 0, kind: { type: 'paragraph' }, range: { start: 0, end: 17 }, depth: 0, inlines: [{ type: 'call', name: 'align', args: [{ type: 'value', name: null, source: 'center', range: { start: 7, end: 13 } }, { type: 'content', name: null, inlines: [], range: { start: 14, end: 16 } }], range: { start: 0, end: 16 }, marks: [] }] }] } as unknown as EditorView;
    const one = open(empty);
    act(() => one.editor.reveal(15));
    fireEvent.keyDown(one.box, { key: 'Enter' });
    await waitFor(() => expect(one.edits).toEqual([{ op: 'setSide', first: 0, last: 0, side: null, at: 15 }]));
    cleanup();

    const { edits, editor } = open();
    act(() => editor.reveal(at('mother')));
    act(() => editor.setKind({ type: 'paragraph' }));
    act(() => editor.setKind({ type: 'heading', level: 1 }));
    // The first of its level has the others where it was.
    await waitFor(() => expect(edits).toEqual([{ op: 'setBlockKind', block: blockOf('mother'), kind: { type: 'heading', level: 1 }, at: at('mother') }, { op: 'setDocSetting', rule: 'heading', name: 'align 1', value: 'center' }]));
  });

  it('keeps the cursor on a line in the middle that becomes a heading (issue #438)', async () => {
    const words = (start: number, end: number, text: string) => ({ type: 'text', text, range: { start, end }, exact: true, marks: [] });
    const line = (source: string) => {
      const start = source.indexOf('#align(');
      return { index: 2, kind: { type: 'paragraph' }, range: { start, end: start + 20 }, depth: 0, inlines: [{ type: 'call', name: 'align', args: [{ type: 'value', name: null, source: 'center', range: { start: start + 7, end: start + 13 } }, { type: 'content', name: null, inlines: [words(start + 15, start + 19, 'Gala')], range: { start: start + 14, end: start + 20 } }], range: { start, end: start + 20 }, marks: [] }] };
    };
    const first = { index: 0, kind: { type: 'paragraph' }, range: { start: 0, end: 4 }, depth: 0, inlines: [words(0, 4, 'Fair')] };
    const heading = (start: number) => ({ index: 2, kind: { type: 'heading', level: 1 }, range: { start, end: start + 6 }, depth: 0, inlines: [words(start + 2, start + 6, 'Gala')] });
    const before = 'Fair\n\n#align(center)[Gala]\n';
    const rule = '#show heading.where(level: 1): set align(center)\n\n';
    const move = (n: number) => ({ ...first, range: { start: n, end: n + 4 }, inlines: [words(n, n + 4, 'Fair')] });
    const answers = [
      { source: 'Fair\n\n= Gala\n', blocks: [first, heading(6)], caret: 12 },
      { source: `${rule}Fair\n\n= Gala\n`, blocks: [move(rule.length), heading(rule.length + 6)] },
    ] as unknown as EditorView[];
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={{ source: before, blocks: [first, line(before)] } as unknown as EditorView} send={async () => answers.shift()!} onView={() => {}} onRefused={() => {}} />);
    act(() => ref.current!.reveal(before.indexOf('Gala') + 4));
    act(() => ref.current!.setKind({ type: 'heading', level: 1 }));
    await waitFor(() => expect(answers).toHaveLength(0));
    await waitFor(() => expect(ref.current!.selection()).toMatchObject({ from: rule.length + 12, to: rule.length + 12 }));
  });

  it('moves the headings of a level together (issue #438)', async () => {
    const heading = (index: number, start: number) => ({ index, kind: { type: 'heading', level: 2 }, range: { start, end: start + 6 }, depth: 0, inlines: [{ type: 'text', text: 'One', range: { start: start + 3, end: start + 6 }, exact: true, marks: [] }] });
    const view = (headingSides?: HeadingSides) => ({ source: '== One\n\n== Two\n', blocks: [heading(0, 0), heading(2, 8)], settings: { headingSides } }) as unknown as EditorView;
    const put = async (view: EditorView, sides: HeadingSides) => {
      const { edits, editor, box } = open(view, sides);
      act(() => editor.reveal(3));
      act(() => void editor.toggleSide('center'));
      await waitFor(() => expect(edits).toHaveLength(1));
      const drawn = box.parentElement!.style.getPropertyValue('--h2-side');
      cleanup();
      return [(edits[0] as Extract<Edit, { op: 'setDocSetting' }>).value, drawn];
    };
    expect(await put(view(), {})).toEqual(['center', '']);
    expect(await put(view({ 2: 'center' }), { 2: 'center' })).toEqual([null, 'center']);
    // A chapter whose main file has them in the middle says otherwise for its own.
    expect(await put(view(), { 2: 'center' })).toEqual(['left', 'center']);
  });

  it('has the title in the middle by a rule, so that it can still be written in (issue #430)', async () => {
    const view = middle as EditorView;
    const { edits, editor, box } = open(view);
    const title = box.querySelector<HTMLElement>('.q-title')!;
    expect(title.textContent).toBe('Menu');
    expect(title.style.textAlign).toBe('center');
    act(() => editor.reveal(view.source.indexOf('Menu')));
    act(() => void editor.toggleSide('center'));
    await waitFor(() => expect(edits).toEqual([{ op: 'setDocSetting', rule: 'title', name: 'align', value: null }]));
    act(() => void editor.toggleSide('right'));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'setDocSetting', rule: 'title', name: 'align', value: 'right' }));
  });
});
