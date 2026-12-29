// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A table of contents and page breaks (issue #199). pieces-view.json is what
// the shell's mapper answers.

import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { DOMSerializer } from 'prosemirror-model';

import { build, pieceIn, pieceOf } from './model.ts';
import type { Arg, Edit, EditorView, Piece, Printed, Running } from './model.ts';
import { PieceDialog } from './PageTools.tsx';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import pieces from './pieces-view.json';
import sample from './sample-view.json';
import restarts from './restarts-view.json';
import turns from './turns-view.json';

const view = pieces as EditorView;
const at = (words: string) => view.source.indexOf(words);

function open(shown = view) {
  const edits: Edit[] = [];
  const onPiece = vi.fn();
  const onThing = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  const { container } = render(
    <VisualEditor
      ref={ref}
      file="pieces.typ"
      view={shown}
      send={async (e) => {
        edits.push(e);
        return shown;
      }}
      onView={() => {}}
      onRefused={() => {}}
      onPiece={onPiece}
      onThing={onThing}
    />,
  );
  return { edits, onPiece, onThing, editor: ref.current!, box: within(container).getByRole('textbox') };
}

function form(piece: Piece | null, onSide = false) {
  const sent: Edit[] = [];
  render(<PieceDialog piece={piece} onSide={onSide} at={7} refused={null} send={async (e) => void sent.push(e)} onClose={() => {}} />);
  return { sent, user: userEvent.setup() };
}

const found = view.blocks.flatMap((b) => pieceOf(b) ?? []);

describe('a table of contents and page breaks (issue #199)', () => {
  it('draws each as what it is, with what it is set to', () => {
    expect(build(view).blocks.flatMap((b) => b.piece ?? [])).toEqual(['outline', 'pagebreak', 'pagebreak', 'outline', 'outline']);
    const { box } = open();
    expect([...box.querySelectorAll('.q-piece')].map((n) => [...n.children].map((c) => c.textContent).join(': '))).toEqual([
      'Table of contents: What is in it, down to heading 2',
      'Page break',
      'Page break: to a right-hand page',
      'Table of contents',
      'Table of contents',
    ]);
    // One that lists figures is not for the form.
    expect(found.map((p) => p.plain)).toEqual([true, true, true, false, true]);
  });

  it('lists what the pages have in each table of contents', () => {
    const line = (level: number, number: string, words: string, page: string) => ({ level, number, words, page });
    const contents = [[line(2, '1.1', 'Boats', '3'), line(3, '', 'Sails', '4')], [], [line(1, '', 'Last', '')]];
    const { doc } = build(view, [], undefined, undefined, undefined, undefined, { references: new Map(), contents });
    const drawn: string[][] = [];
    doc.descendants((n) => {
      if (n.type.name !== 'piece' || n.attrs['name'] !== 'outline') return;
      const { dom } = DOMSerializer.renderSpec(document, n.type.spec.toDOM!(n));
      drawn.push([...(dom as Element).querySelectorAll('li')].map((li) => `${[...li.children].map((c) => c.textContent).join('|')} ${li.style.paddingInlineStart}`));
    });
    expect(drawn).toEqual([['1.1|Boats|3 0em', 'Sails|4 1.5em'], [], ['Last 0em']]);
  });

  it('lists the sources under the name of their list', () => {
    const source = 'Told so @a.\n\n#bibliography("refs.bib")\n';
    const at = source.indexOf('#bib');
    const call = { type: 'call' as const, name: 'bibliography', args: [], marks: [], range: { start: at, end: at + 25 } };
    const one: EditorView = { ...view, source, blocks: [{ ...view.blocks[0]!, index: 0, kind: { type: 'paragraph' }, range: { start: at, end: at + 26 }, inlines: [call] }] };
    const chip = (printed: Printed) => {
      let dom: Node | null = null;
      build(one, [], undefined, undefined, undefined, undefined, printed).doc.descendants((n) => {
        if (n.type.name === 'chip') dom = DOMSerializer.renderSpec(document, n.type.spec.toDOM!(n)).dom;
      });
      return (dom as unknown as Element).outerHTML.replace(/ (title|style|contenteditable)="[^"]*"/g, '');
    };
    const sources = [[{ level: 1, number: '[1]', words: 'A. Smith, Training at sea. 2024.', page: '' }]];
    expect(chip({ references: new Map(), sources })).toBe('<span class="q-chip q-chip-call q-sources">Bibliography<ul class="q-contents"><li><span class="q-contents-number">[1]</span><span class="q-contents-words">A. Smith, Training at sea. 2024.</span></li></ul></span>');
    expect(chip({ references: new Map() })).toBe('<span class="q-chip q-chip-call">Bibliography</span>');
  });

  it('leaves arguments worked out by code to the Typst view', () => {
    const piece = (name: string, args: Arg[]) => pieceOf({ ...view.blocks[found[0]!.block]!, inlines: [{ type: 'call', name, args, marks: [], range: { start: 0, end: 1 } }] });
    const code = (name: string): Arg => ({ type: 'chip', name, range: { start: 0, end: 1 } });
    for (const p of [piece('outline', [code('depth')]), piece('outline', [code('title')]), piece('pagebreak', [code('to')])]) expect(p?.plain).toBe(false);
    for (const p of [piece('outline', []), piece('pagebreak', [])]) expect(p?.plain).toBe(true);
  });

  it('adds after the one that is selected, whatever stands right above it', async () => {
    const { box, editor, edits } = open();
    const last = view.source.lastIndexOf('#outline()');
    act(() => editor.reveal(last));
    expect(box.querySelectorAll('.q-piece')[4]!.classList.contains('ProseMirror-selectednode')).toBe(true);
    // The last block has the file's last line break in it.
    expect(editor.selection()?.from).toBe(view.source.length);
    fireEvent.keyDown(box, { key: 'Enter', ctrlKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'insertPageBreak', at: view.source.length }]));
  });

  it('keeps the selected words of a cell, since the page starts after its table', async () => {
    const table = sample as EditorView;
    const { box, edits, editor } = open(table);
    act(() => void editor.find('Ann', true, 0));
    fireEvent.keyDown(box, { key: 'Enter', ctrlKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'insertPageBreak', at: new TextEncoder().encode(table.source.split('Ann')[0]).length }]));
    // Words in a paragraph make way for it.
    const plain = open();
    act(() => void plain.editor.find('words', true, 0));
    fireEvent.keyDown(plain.box, { key: 'Enter', ctrlKey: true });
    await waitFor(() => expect(plain.edits[0]).toEqual({ op: 'deleteRange', from: at('words'), to: at('words') + 5, then: true }));
  });

  it('opens one with Enter once it is selected', async () => {
    const { box, editor, onPiece, onThing } = open();
    act(() => editor.reveal(at('First')));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(onThing).toHaveBeenLastCalledWith('Table of contents'));
    // What is added from the bar goes after it.
    expect(editor.selection()?.to).toBe(at('\n\nFirst'));
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onPiece).toHaveBeenCalledWith(found[0]!.block);
  });

  it('starts a page at the cursor with Ctrl+Enter', async () => {
    const { box, edits, editor } = open();
    act(() => editor.reveal(at('words')));
    fireEvent.keyDown(box, { key: 'Enter', ctrlKey: true });
    await waitFor(() => expect(edits).toEqual([{ op: 'insertPageBreak', at: at('words') }]));
  });

  it('moves the paragraph the cursor is in, or what is selected, with Alt+Shift and an arrow', async () => {
    const { box, edits, editor } = open();
    const block = (words: string) => view.blocks.find((b) => b.range.start <= at(words) && at(words) < b.range.end)!;
    act(() => editor.reveal(at('words')));
    fireEvent.keyDown(box, { key: 'ArrowUp', altKey: true, shiftKey: true });
    const words = { first: block('words').index, last: block('words').index };
    await waitFor(() => expect(edits).toEqual([{ op: 'moveBlocks', ...words, up: true, from: at('words'), to: at('words') }]));
    // The arrows alone, or with one of the two keys, only move the cursor.
    for (const keys of [{}, { altKey: true }, { shiftKey: true }, { ctrlKey: true, shiftKey: true }]) fireEvent.keyDown(box, { key: 'ArrowUp', ...keys });
    // A contents list, page break or chapter is moved whole.
    const last = view.source.lastIndexOf('#outline()');
    const list = view.blocks.find((b) => b.range.start === last)!.index;
    act(() => editor.reveal(last));
    act(() => editor.move(true));
    await waitFor(() => expect(edits).toHaveLength(2));
    expect(edits[1]).toEqual({ op: 'moveBlocks', first: list, last: list, up: true, from: last, to: last });
  });

  it('takes out a page break with one Backspace, and selects a table of contents first', async () => {
    const { box, edits, editor, onThing } = open();
    act(() => editor.reveal(at('Second')));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toEqual([{ op: 'removePiece', block: found[1]!.block }]));
    act(() => editor.reveal(at('First')));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(onThing).toHaveBeenLastCalledWith('Table of contents'));
    expect(edits).toHaveLength(1);
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'removePiece', block: found[0]!.block }));
  });

  it('adds a table of contents, with the title and depth when they are chosen', async () => {
    const { sent, user } = form(null);
    await user.click(screen.getByRole('button', { name: 'Add contents' }));
    await user.type(screen.getByRole('textbox', { name: /Title/ }), 'In this report');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Headings to list' }), 'Down to heading 2');
    await user.click(screen.getByRole('button', { name: 'Add contents' }));
    await user.click(screen.getByRole('checkbox', { name: 'Show a title above it' }));
    await user.click(screen.getByRole('button', { name: 'Add contents' }));
    expect(sent).toEqual([
      { op: 'insertContents', at: 7 },
      { op: 'insertContents', at: 7, title: 'In this report', depth: 2 },
      { op: 'insertContents', at: 7, title: '', depth: 2 },
    ]);
  });

  it('adds a list of figures or tables, with a title of its own', async () => {
    const { sent, user } = form(null);
    const list = screen.getByRole('combobox', { name: 'What to list' });
    await user.selectOptions(list, 'Figures that have a caption');
    expect(screen.queryByRole('combobox', { name: 'Headings to list' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Add contents' }));
    await user.selectOptions(list, 'Tables that have a caption');
    await user.click(screen.getByRole('button', { name: 'Add contents' }));
    // A title the person wrote stays.
    await user.type(screen.getByRole('textbox', { name: /Title/ }), ' in full');
    await user.selectOptions(list, 'Headings');
    await user.click(screen.getByRole('button', { name: 'Add contents' }));
    expect(sent).toEqual([
      { op: 'insertContents', at: 7, of: 'figures', title: 'Figures' },
      { op: 'insertContents', at: 7, of: 'tables', title: 'Tables' },
      { op: 'insertContents', at: 7, title: 'Tables in full' },
    ]);
  });

  it('reads what a list is of', () => {
    const arg = (name: string, source: string) => ({ type: 'value', name, source, range: { start: 0, end: 0 } });
    const outline = (...args: unknown[]) => pieceOf({ index: 3, kind: { type: 'paragraph' }, range: { start: 0, end: 9 }, inlines: [{ type: 'call', name: 'outline', range: { start: 0, end: 9 }, args }] } as unknown as Parameters<typeof pieceOf>[0]);
    expect(outline()).toMatchObject({ of: 'headings', plain: true });
    expect(outline(arg('target', 'figure.where(kind: image)'))).toMatchObject({ of: 'figures', plain: true });
    expect(outline(arg('target', 'figure.where(kind: table)'))).toMatchObject({ of: 'tables', plain: true });
    expect(outline(arg('target', 'heading.where(level: 1)'))).toMatchObject({ plain: false });
    const at = found[0]!.block;
    const figures = { ...view, blocks: view.blocks.map((b) => (b.index === at ? { ...b, inlines: [{ type: 'call', name: 'outline', range: b.range, marks: [], args: [arg('target', 'figure.where(kind: image)')] }] } : b)) } as unknown as EditorView;
    expect(build(figures).doc.child(1).attrs).toMatchObject({ label: 'List of figures', detail: null });
  });

  it('changes and takes out the ones that are there', async () => {
    const { sent, user } = form(found[0]!);
    expect(screen.getByRole<HTMLInputElement>('textbox', { name: /Title/ }).value).toBe('What is in it');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Headings to list' }), 'All of them');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    await user.click(screen.getByRole('button', { name: 'Remove' }));
    const { block } = found[0]!;
    expect(sent).toEqual([
      { op: 'setContents', block, title: 'What is in it' },
      { op: 'removePiece', block },
    ]);
  });

  it('says which page follows a page break', async () => {
    const { sent, user } = form(found[2]!);
    expect(screen.getByRole<HTMLInputElement>('radio', { name: 'The next right-hand page' }).checked).toBe(true);
    await user.click(screen.getByRole('radio', { name: 'The next page' }));
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(sent).toEqual([{ op: 'setPageBreak', block: found[2]!.block, next: 'any' }]);
  });

  it('turns the pages after it on their side and back (issue #277)', async () => {
    const turned = turns as EditorView;
    const { box } = open(turned);
    // Not the one for the whole document, or one that sets more.
    expect([...box.querySelectorAll('.q-piece')].map((n) => [...n.children].map((c) => c.textContent).join(': '))).toEqual(['Page break: to pages on their side', 'Page break', 'Page break: to upright pages']);
    const there = turned.blocks.flatMap((b) => pieceIn(turned, b.index) ?? []);
    expect(there.map((t) => [t.piece.name === 'pagebreak' && t.piece.side, t.before])).toEqual([[true, false], [null, true], [false, true]]);
    expect(pieceIn({ ...turned, settings: { flipped: 'true' } }, there[0]!.piece.block)?.before).toBe(true);

    // In a chapter the whole document's is in another file.
    expect(pieceIn(turned, there[0]!.piece.block, true)?.before).toBe(true);

    const first = form(there[0]!.piece);
    const box1 = screen.getByRole<HTMLInputElement>('checkbox', { name: /on their side/ });
    expect(box1.checked).toBe(true);
    expect(screen.queryByRole('radio')).toBeNull();
    await first.user.click(screen.getByRole('button', { name: 'Save' }));
    await first.user.click(box1);
    await first.user.click(screen.getByRole('radio', { name: 'The next page' }));
    await first.user.click(screen.getByRole('button', { name: 'Save' }));
    const { block } = there[0]!.piece;
    expect(first.sent).toEqual([
      { op: 'setPageBreak', block, next: 'any', side: true },
      { op: 'setPageBreak', block, next: 'any' },
    ]);
    cleanup();

    const second = form(there[1]!.piece, true);
    await second.user.click(screen.getByRole('checkbox', { name: 'Turn the pages after it upright again' }));
    await second.user.click(screen.getByRole('button', { name: 'Save' }));
    expect(second.sent).toEqual([{ op: 'setPageBreak', block: there[1]!.piece.block, next: 'any', side: false }]);
  });

  it('starts the page numbers again (issue #447)', async () => {
    const view = restarts as EditorView;
    const { box } = open(view);
    expect([...box.querySelectorAll('.q-piece')].map((n) => [...n.children].map((c) => c.textContent).join(': '))).toEqual([
      'Page break: to a right-hand page, page numbers start again at 1',
      'Page break: to pages on their side',
      'Page break: page numbers start again at 20',
    ]);
    const there = view.blocks.flatMap((b) => pieceIn(view, b.index) ?? []);
    // One that has pages count again leaves them on their side.
    expect(there.map((t) => t.before)).toEqual([false, false, true]);

    const { block } = there[0]!.piece;
    const old = form(there[0]!.piece);
    const first = screen.getByRole<HTMLInputElement>('textbox', { name: 'First number' });
    const look = screen.getByRole<HTMLSelectElement>('combobox', { name: 'How they look from there' });
    expect([first.value, look.value]).toEqual(['1', '"1"']);
    // No figure at all is not sent.
    await old.user.clear(first);
    await old.user.click(screen.getByRole('button', { name: 'Save' }));
    expect(screen.getByText(/in figures, from 0 to 9999/)).toBeTruthy();
    await old.user.type(first, '5');
    await old.user.selectOptions(look, 'As before');
    await old.user.click(screen.getByRole('button', { name: 'Save' }));
    await old.user.click(screen.getByRole('checkbox', { name: 'Start the page numbers again after it' }));
    await old.user.click(screen.getByRole('button', { name: 'Save' }));
    expect(old.sent).toEqual([
      { op: 'setPageBreak', block, next: 'odd', restart: { from: 5 } },
      { op: 'setPageBreak', block, next: 'odd' },
    ]);
  });

  it('numbers the pages before them i, ii, iii in the same dialog', async () => {
    const running = { top: false, side: 'center', header: 'Tides', footer: '', headerByHand: false, footerByHand: false, later: false } as const;
    const sent: unknown[] = [];
    const add = (r: Running) => {
      cleanup();
      sent.length = 0;
      render(<PieceDialog piece={null} first="pages" at={7} running={r} refused={null} send={async (...all) => void sent.push(...all)} onClose={() => {}} />);
      return userEvent.setup();
    };
    const all = { op: 'setRunning', top: false, side: 'center', header: 'Tides', footer: '', mark: '', frame: null, behind: null, bareFirst: false, chapter: false, beside: false };
    let user = add({ ...running, numbers: '"1"' });
    await user.click(screen.getByRole('checkbox', { name: /Number the pages before it/ }));
    await user.click(screen.getByRole('radio', { name: 'The next right-hand page' }));
    await user.click(screen.getByRole('button', { name: 'Add' }));
    expect(sent).toEqual([
      { op: 'insertPageBreak', at: 7, next: 'odd', restart: { from: 1, look: '"1"' } },
      { ...all, numbers: '"i"' },
    ]);
    // Pages with no numbers get them, or nobody would see it.
    user = add(running);
    expect(screen.getByText(/The pages have no numbers yet/)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Add' }));
    expect(sent).toEqual([{ op: 'insertPageBreak', at: 7, next: 'any', restart: { from: 1 } }, { ...all, numbers: '"1"' }]);
    // A design has its own.
    user = add({ ...running, look: 'report' });
    expect(screen.queryByRole('checkbox')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Add' }));
    expect(sent).toEqual([{ op: 'insertPageBreak', at: 7, next: 'any', restart: { from: 1 } }]);
  });

  it('leaves one with settings of its own to the Typst view', () => {
    form(found[3]!);
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Remove' }).disabled).toBe(false);
  });
});
