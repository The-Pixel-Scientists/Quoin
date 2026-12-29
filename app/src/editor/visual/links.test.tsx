// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Links, dressed words, and changing a footnote, link or reference that is
// in the writing already (issue #186). links-view.json is what the shell's
// mapper answers for a document with each of them.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { EditorView as PMView } from 'prosemirror-view';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { CitationDialog } from './CitationDialog.tsx';
import { InsertDialogs } from './InsertTools.tsx';
import type { Asking, Changing } from './InsertTools.tsx';
import { addressBefore, addressIn, build, linkAt, toPm, toSourceRange, wordsInView } from './model.ts';
import type { Edit, EditorView, Printed, RefTarget, Swap } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import stored from './links-view.json';
import sample from './sample-view.json';

const view = stored as unknown as EditorView;
const at = (piece: string) => view.source.indexOf(piece);
const link = { from: at('#link("https://a.org")'), to: at(' today'), url: 'https://a.org' };

describe('links and dressed words in the writing', () => {
  const built = build(view);
  const { doc } = built;

  it('shows their words, not the name of the call', () => {
    const text = doc.textBetween(0, doc.content.size, '\n', (n) => `[${n.attrs['label'] as string}]`);
    expect(text).toContain('See the whole report today, or [https://b.org] now.');
    expect(text).toContain('unbreakable and lined above [https://c.org]');
    const node = doc.nodeAt(toPm(built, at('break]') + 1))!;
    expect(node.marks.map((m) => m.type.name)).toEqual(['strong']);
  });

  it('types beside a link at either end, and inside it between', () => {
    const start = toPm(built, at('the *whole'));
    const end = toPm(built, at('] today'));
    expect(doc.textBetween(start, end)).toBe('the whole report');
    expect(toSourceRange(built, end, end)).toEqual({ from: link.to, to: link.to });
    expect(toSourceRange(built, start + 2, start + 2)!.from).toBe(at('e *whole'));
    // What is deleted or selected is the words.
    expect(toSourceRange(built, start, end)).toEqual({ from: at('the *whole'), to: at('] today') });
    expect(toSourceRange(built, end - 1, end)).toEqual({ from: at('t] today'), to: at('] today') });
  });

  it('reads a word that is bold only in part as one word', () => {
    const words = wordsInView(view);
    expect(words).toContain('unbreakable');
    expect(words).not.toContain('un');
    render(<VisualEditor file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} misspelt={new Set(['unbreakable'])} />);
    expect([...document.querySelectorAll('.q-misspelt')].map((e) => e.textContent).join('')).toBe('unbreakable');
  });

  it('knows which link the cursor or the selection is in', () => {
    const start = toPm(built, at('the *whole'));
    const end = toPm(built, at('] today'));
    expect(linkAt(doc, start + 1, start + 1)).toEqual(link);
    expect(linkAt(doc, start, end)).toEqual(link);
    expect(linkAt(doc, start - 2, end)).toBe('mixed');
    expect(linkAt(doc, start - 3, start - 1)).toBeNull();
    const above = toPm(built, at('above')) + 1;
    expect(linkAt(doc, above, above)).toMatchObject({ from: at('#link(<start>)'), url: null });
  });
});

describe('what a cross-reference says (issue #325)', () => {
  const pages = (words: string): Printed => ({ references: new Map([['start', words]]) });
  const shown = () => [...document.querySelectorAll('.q-chip-ref')].map((c) => c.textContent);

  it('is what the page prints, once there is a page, and what it points at until then', () => {
    const chip = (v: EditorView, printed?: Printed) => {
      const found: Record<string, unknown>[] = [];
      build(v, undefined, undefined, undefined, undefined, undefined, printed).doc.descendants((n) => void (n.attrs['kind'] === 'ref' && found.push(n.attrs)));
      return found[0];
    };
    expect(chip(view)).toMatchObject({ label: 'Start' });
    expect(chip(view, pages('Section 1'))).toMatchObject({ label: 'Section 1', title: 'A cross-reference to the heading “Start”. Its number follows the page. Click to change it.' });
    // One with a word of its own prints that word, not the usual one.
    const both: Printed = { references: new Map([['start', 'Section 1'], ['start[Part]', 'Part 1']]) };
    const own = JSON.parse(JSON.stringify(view, (_, v: unknown) => ((v as { type?: string } | null)?.type === 'ref' ? { ...(v as object), words: 'Part' } : v))) as EditorView;
    expect(chip(own, both)).toMatchObject({ label: 'Part 1' });
    expect(chip(own, pages('Section 1'))).toMatchObject({ label: 'Start' });
    // The longer way to write one, as Quoin does where it touches a word.
    const range = { start: 0, end: 1 };
    const called = (...args: object[]) => ({ source: '', targets: view.targets, blocks: [{ index: 0, depth: 0, kind: { type: 'paragraph' }, range, inlines: [{ type: 'call', name: 'ref', marks: [], range, args: [{ type: 'value', name: null, source: '<start>', range }, ...args] }] }] }) as unknown as EditorView;
    const every: Printed = { references: new Map([...both.references, ['start[]', '1'], ['start(page)', 'page 3']]) };
    expect(chip(called(), every)).toMatchObject({ label: 'Section 1' });
    expect(chip(called({ type: 'value', name: 'supplement', source: 'auto', range }), every)).toMatchObject({ label: 'Section 1' });
    expect(chip(called({ type: 'value', name: 'supplement', source: 'none', range }), every)).toMatchObject({ label: '1' });
    expect(chip(called({ type: 'content', name: 'supplement', range, inlines: [{ type: 'text', text: 'Part', range, exact: true, marks: [] }] }), every)).toMatchObject({ label: 'Part 1' });
    expect(chip(called({ type: 'value', name: 'form', source: '"page"', range }), every)).toMatchObject({ label: 'page 3' });
  });

  it('follows new numbers without moving the cursor back to the last edit', async () => {
    const ref = createRef<VisualEditorHandle>();
    const props = { ref, file: 'main.typ', view, onView: () => {}, onRefused: () => {}, send: async () => ({ ...view, caret: at('See') }) };
    const { rerender } = render(<VisualEditor {...props} printed={pages('Section 1')} />);
    expect(shown()[0]).toContain('Section 1');
    fireEvent.keyDown(screen.getByRole('textbox', { name: 'Visual editor for main.typ' }), { key: 'Enter' });
    await waitFor(() => expect(ref.current!.selection()).toMatchObject({ from: at('See') }));
    act(() => ref.current!.reveal(at('today')));
    rerender(<VisualEditor {...props} printed={pages('Section 2')} />);
    expect(shown()[0]).toContain('Section 2');
    expect(ref.current!.selection()).toMatchObject({ from: at('today') });
  });

  it('leaves a chosen picture chosen', () => {
    const picture = sample as unknown as EditorView;
    const ref = createRef<VisualEditorHandle>();
    const props = { ref, file: 'main.typ', view: picture, onView: () => {}, onRefused: () => {}, send: async () => picture };
    const numbered = (n: string): Printed => ({ references: new Map([['intro', n]]) });
    const { rerender } = render(<VisualEditor {...props} printed={numbered('Section 1')} />);
    const image = picture.source.indexOf('image("a.png")');
    act(() => ref.current!.reveal(new TextEncoder().encode(picture.source.slice(0, image)).length));
    expect(document.querySelectorAll('.ProseMirror-selectednode')).toHaveLength(1);
    rerender(<VisualEditor {...props} printed={numbered('Section 2')} />);
    expect(shown()[0]).toContain('Section 2');
    expect(document.querySelectorAll('.ProseMirror-selectednode')).toHaveLength(1);
  });

  it('leaves alone a word that an input method is composing', () => {
    const props = { file: 'main.typ', view, onView: () => {}, onRefused: () => {}, send: async () => view };
    const { rerender } = render(<VisualEditor {...props} printed={pages('Section 1')} />);
    fireEvent.compositionStart(screen.getByRole('textbox', { name: 'Visual editor for main.typ' }));
    rerender(<VisualEditor {...props} printed={pages('Section 2')} />);
    expect(shown()[0]).toContain('Section 1');
  });
});

describe('the numbers of headings and captions (issue #325)', () => {
  it('stand before them as on the page, and are no part of the words', () => {
    const text = '= One\n\n#figure(image("a.png"), caption: [Dot])\n\n= Two';
    const spot = (piece: string) => ({ start: text.indexOf(piece), end: text.indexOf(piece) + piece.length });
    const words = (piece: string) => ({ type: 'text', text: piece, exact: true, marks: [], range: spot(piece) });
    const call = { type: 'call', name: 'figure', marks: [], range: spot('#figure(image("a.png"), caption: [Dot])'), args: [{ type: 'call', name: null, callee: 'image', range: spot('image("a.png")'), args: [{ type: 'value', name: null, source: '"a.png"', range: spot('"a.png"') }] }, { type: 'content', name: 'caption', range: spot('[Dot]'), inlines: [words('Dot')] }] };
    const heading = (index: number, piece: string) => ({ index, depth: 0, kind: { type: 'heading', level: 1 }, range: spot(`= ${piece}`), inlines: [words(piece)] });
    const numbered = { source: text, counted: { headings: [0, text.indexOf('= Two')], figures: [text.indexOf('figure(')] }, blocks: [heading(0, 'One'), { index: 1, depth: 0, kind: { type: 'paragraph' }, range: call.range, inlines: [call] }, heading(2, 'Two')] } as unknown as EditorView;
    const printed: Printed = { references: new Map(), headings: ['1.', ''], figures: ['Figure 1:'] };
    render(<VisualEditor file="main.typ" view={numbered} printed={printed} send={async () => numbered} onView={() => {}} onRefused={() => {}} />);
    expect([...document.querySelectorAll('.q-heading, .q-caption')].map((e) => [e.getAttribute('data-before'), e.textContent])).toEqual([['1.', 'One'], ['Figure 1:', 'Dot'], [null, 'Two']]);
  });
});

describe('opening what is there to change it', () => {
  function setup(answer: EditorView = view) {
    const edits: Edit[] = [];
    const onChip = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    const send = async (e: Edit) => (edits.push(e), answer);
    render(<VisualEditor ref={ref} file="main.typ" view={view} send={send} onView={() => {}} onRefused={() => {}} onChip={onChip} />);
    return { edits, onChip, ref, box: screen.getByRole('textbox', { name: 'Visual editor for main.typ' }) };
  }

  it('opens a footnote, reference or address with Enter', () => {
    const { onChip, ref, box } = setup();
    for (const piece of ['#footnote', '@start', 'https://b.org', '#link("https://c.org")']) {
      act(() => ref.current!.reveal(at(piece)));
      fireEvent.keyDown(box, { key: 'ArrowRight', keyCode: 39 });
      fireEvent.keyDown(box, { key: 'Enter' });
    }
    expect(onChip.mock.calls.map(([c]) => c)).toEqual([
      { kind: 'footnote', from: at('#footnote'), to: at(' And'), target: null },
      { kind: 'ref', from: at('@start'), to: at(' says'), target: 'start' },
      { kind: 'link', from: at('https://b.org'), to: at(' now'), target: 'https://b.org' },
      { kind: 'link', from: at('#link("https://c.org")'), to: at('.\n\nAs'), target: 'https://c.org' },
    ]);
  });

  it('deletes a selected footnote', async () => {
    const { edits, ref, box } = setup();
    act(() => ref.current!.reveal(at('#footnote')));
    fireEvent.keyDown(box, { key: 'ArrowRight', keyCode: 39 });
    fireEvent.keyDown(box, { key: 'Delete' });
    await waitFor(() => expect(edits).toEqual([{ op: 'deleteRange', from: at('#footnote'), to: at(' And') }]));
  });

  it('puts what replaces a whole link where the shell left the cursor', async () => {
    // The link went with its words, so its start is where typing goes.
    const { edits, ref, box } = setup({ ...view, caret: at('#link(<start>)') });
    act(() => void ref.current!.find('above', false, 0));
    const paste = new Event('paste', { bubbles: true, cancelable: true });
    Object.assign(paste, { clipboardData: { getData: () => 'it', items: [], files: [], types: ['text/plain'] } });
    fireEvent(box, paste);
    await waitFor(() =>
      expect(edits).toEqual([
        { op: 'deleteRange', from: at('above]'), to: at('] #link("https://c'), then: true },
        { op: 'pasteText', at: at('#link(<start>)'), text: 'it' },
      ]),
    );
  });
});

describe('the dialogs that change them', () => {
  const targets: RefTarget[] = [
    { name: 'intro', kind: 'heading', text: 'Notes', range: { start: 14, end: 21 } },
    { name: 'fig:dot', kind: 'figure', text: 'A small dot', range: { start: 175, end: 184 } },
  ];
  function setup(asking: Asking, change: Changing) {
    const edits: Edit[] = [];
    const onClose = vi.fn();
    const spot = { from: change.from, to: change.to, block: null, change };
    render(<InsertDialogs asking={asking} at={spot} targets={targets} apply={async (e) => (edits.push(e), null)} onClose={onClose} />);
    return { edits, onClose, user: userEvent.setup() };
  }

  it('changes a footnote’s words', async () => {
    const { edits, user } = setup('footnote', { from: 5, to: 20, now: 'One note.' });
    const box = screen.getByRole('textbox', { name: 'Footnote' }) as HTMLTextAreaElement;
    expect(box.value).toBe('One note.');
    await user.type(box, ' More.{Enter}');
    await waitFor(() => expect(edits).toEqual([{ op: 'setNote', from: 5, to: 20, text: 'One note. More.' }]));
  });

  it('leaves the address of a phone link alone', async () => {
    const { edits, onClose, user } = setup('link', { from: 5, to: 40, now: 'sms:+441234' });
    await user.click(screen.getByRole('button', { name: 'Save link' }));
    expect(onClose).toHaveBeenCalled();
    expect(edits).toEqual([]);
    const box = screen.getByRole('textbox', { name: 'Web or email address' });
    await user.clear(box);
    await user.type(box, 'tel:+445678{Enter}');
    await waitFor(() => expect(edits).toEqual([{ op: 'setLink', from: 5, to: 40, url: 'tel:+445678' }]));
  });

  it('removes a footnote, and sends nothing when no words changed', async () => {
    const { edits, onClose, user } = setup('footnote', { from: 5, to: 20, now: 'One note.' });
    await user.click(screen.getByRole('button', { name: 'Save footnote' }));
    expect(onClose).toHaveBeenCalled();
    expect(edits).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'Remove footnote' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'deleteRange', from: 5, to: 20 }]));
  });

  it('points a cross-reference at something else, starting from what it points at', async () => {
    const { edits, user } = setup('reference', { from: 5, to: 13, now: 'fig:dot' });
    expect(screen.getByRole('radio', { name: /A small dot/ })).toHaveProperty('checked', true);
    await user.click(screen.getByRole('radio', { name: /Notes/ }));
    await user.click(screen.getByRole('button', { name: 'Save cross-reference' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'pointReference', from: 5, to: 13, label: 'intro' }]));
  });

  it('turns one that says the page into one that says what is there, and back (#533)', async () => {
    const change = { from: 5, to: 13, now: 'fig:dot', page: true };
    const { edits, onClose, user } = setup('reference', change);
    const says = screen.getByRole('combobox', { name: /What it says/ });
    expect(says).toHaveProperty('value', 'page');
    await user.click(screen.getByRole('button', { name: 'Save cross-reference' }));
    expect(edits).toEqual([]);
    expect(onClose).toHaveBeenCalled();
    await user.click(screen.getByRole('radio', { name: /Notes/ }));
    await user.click(screen.getByRole('button', { name: 'Save cross-reference' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'pointReference', from: 5, to: 13, label: 'intro' }]));
    await user.selectOptions(says, 'number');
    await user.click(screen.getByRole('button', { name: 'Save cross-reference' }));
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'pointReference', from: 5, to: 13, label: 'intro', page: false }));
  });

  it('does not move a reference to another file on its own', () => {
    setup('reference', { from: 5, to: 13, now: 'elsewhere' });
    expect(screen.getAllByRole('radio').every((r) => !(r as HTMLInputElement).checked)).toBe(true);
    expect(screen.getByText('It points at @elsewhere now, and nothing in the document has that name.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Save cross-reference' })).toHaveProperty('disabled', true);
  });

  it('changes where a link goes, or removes it and keeps the words', async () => {
    const { edits, user } = setup('link', { from: 5, to: 40, now: 'https://a.org' });
    const box = screen.getByRole('textbox', { name: 'Web or email address' });
    await user.clear(box);
    await user.type(box, 'b.org{Enter}');
    await user.click(screen.getByRole('button', { name: 'Remove link' }));
    await waitFor(() =>
      expect(edits).toEqual([
        { op: 'setLink', from: 5, to: 40, url: 'https://b.org' },
        { op: 'removeLink', from: 5, to: 40 },
      ]),
    );
  });

  it('changes a citation', async () => {
    const edits: Edit[] = [];
    const entries = [
      { key: 'ada', title: 'Sketch', authors: 'Lovelace', year: 1843, file: 'refs.bib' },
      { key: 'turing', title: 'Numbers', authors: 'Turing', year: 1936, file: 'refs.bib' },
    ];
    render(<CitationDialog open at={9} change={{ from: 5, to: 9, now: 'turing' }} bibliography={{ entries, styles: [], problems: [] }} call={null} apply={async (e) => (edits.push(e), null)} onClose={() => {}} />);
    const user = userEvent.setup();
    expect(screen.getByRole('radio', { name: /Turing/ })).toHaveProperty('checked', true);
    await user.click(screen.getByRole('radio', { name: /Lovelace/ }));
    await user.click(screen.getByRole('button', { name: 'Save citation' }));
    await user.click(screen.getByRole('button', { name: 'Remove citation' }));
    await waitFor(() =>
      expect(edits).toEqual([
        { op: 'pointReference', from: 5, to: 9, label: 'ada' },
        { op: 'deleteRange', from: 5, to: 9 },
      ]),
    );
  });
});

describe('addresses in plain words (issue #242)', () => {
  it('knows an address from the marks round it', () => {
    const of = (words: string) => {
      const a = addressIn(words);
      return a && [words.slice(a.from, a.to), a.url];
    };
    expect(of('https://example.org/a-b?x=1.')).toEqual(['https://example.org/a-b?x=1', 'https://example.org/a-b?x=1']);
    expect(of('(www.example.org/tea),')).toEqual(['www.example.org/tea', 'https://www.example.org/tea']);
    expect(of('https://example.org/Tea_(meal))')).toEqual(['https://example.org/Tea_(meal)', 'https://example.org/Tea_(meal)']);
    expect(of('<Jo.Bloggs@mail.example.org>')).toEqual(['Jo.Bloggs@mail.example.org', 'mailto:Jo.Bloggs@mail.example.org']);
    expect(of('Https://example.org')).toEqual(['Https://example.org', 'https://example.org']);
    for (const words of ['', '.', 'https://', 'www.', 'www.example', 'jo@example', '@smith', 'example.org', 'and/or', 'mailto:']) expect(of(words)).toBeNull();
  });

  /** A paragraph of `words`, as the shell gives it. */
  const saying = (words: string): EditorView => ({
    source: `${words}\n`,
    blocks: [{ index: 0, depth: 0, kind: { type: 'paragraph' }, range: { start: 0, end: words.length }, inlines: [{ type: 'text', text: words, exact: true, marks: [], range: { start: 0, end: words.length } }] }],
  }) as unknown as EditorView;

  const open = (words: string, swaps: Swap[] = []) => {
    let now = saying(words);
    const edits: Edit[] = [];
    let pane: PMView | undefined;
    const update = PMView.prototype.updateState;
    const spy = vi.spyOn(PMView.prototype, 'updateState').mockImplementation(function (this: PMView, state) {
      pane = this;
      update.call(this, state);
    });
    const ref = createRef<VisualEditorHandle>();
    const send = async (e: Edit) => {
      edits.push(e);
      if (e.op === 'insertText') now = { ...saying(now.source.slice(0, e.at) + e.text + now.source.slice(e.at, -1)), caret: e.at + e.text.length };
      return now;
    };
    render(<VisualEditor ref={ref} file="main.typ" view={now} swaps={swaps} send={send} onView={() => {}} onRefused={() => {}} />);
    act(() => ref.current!.reveal(words.length));
    const type = (text: string) => pane!.someProp('handleTextInput', (f) => f(pane!, 0, 0, text, () => pane!.state.tr));
    spy.mockRestore();
    return { edits, type, box: screen.getByRole('textbox') };
  };

  it('links one that a space or Enter ends, and no other', async () => {
    const one = open('See https://a.org.');
    one.type(' ');
    await waitFor(() => expect(one.edits).toHaveLength(2));
    expect(one.edits[1]).toEqual({ op: 'makeLink', from: 4, to: 17, url: 'https://a.org', typed: 19 });
    // The space after it is no longer new.
    one.type('x');
    one.type(' ');
    await new Promise((r) => setTimeout(r, 20));
    expect(one.edits.slice(2)).toEqual([{ op: 'insertText', at: 19, text: 'x ' }]);
  });

  it('links one before a new paragraph', async () => {
    const two = open('Ask jo@a.org');
    fireEvent.keyDown(two.box, { key: 'Enter' });
    await waitFor(() => expect(two.edits).toHaveLength(2));
    expect(two.edits).toEqual([{ op: 'splitBlock', at: 12 }, { op: 'makeLink', from: 4, to: 12, url: 'mailto:jo@a.org', typed: 12 }]);
  });

  it('puts what letters stand for in their place (issue #510)', async () => {
    const swaps = [{ typed: 'teh', becomes: 'the' }, { typed: 'NHS', becomes: 'National Health Service' }];
    const one = open('Over (Teh', swaps);
    one.type(',');
    await waitFor(() => expect(one.edits).toHaveLength(2));
    expect(one.edits[1]).toEqual({ op: 'replaceText', from: 6, to: 9, text: 'The', typed: 10 });
    cleanup();
    // Two at once, the last one first, and only whole words with their own capitals.
    const two = open('S', swaps);
    two.type('teh teh nhs NHS! ');
    await waitFor(() => expect(two.edits).toHaveLength(3));
    expect(two.edits.slice(1)).toMatchObject([{ from: 13, to: 16, text: 'National Health Service' }, { from: 5, to: 8, text: 'the' }]);
    cleanup();
    const three = open('teh', swaps);
    fireEvent.keyDown(three.box, { key: 'Enter' });
    await waitFor(() => expect(three.edits).toHaveLength(2));
    expect(three.edits).toEqual([{ op: 'splitBlock', at: 3 }, { op: 'replaceText', from: 0, to: 3, text: 'the', typed: 3 }]);
  });

  it('links one that is pasted alone', async () => {
    const paste = (box: HTMLElement, text: string) => fireEvent.paste(box, { clipboardData: { getData: (t: string) => (t === 'text/plain' ? text : ''), files: [], types: ['text/plain'], items: [] } });
    const three = open('See ');
    paste(three.box, 'https://a.org/b\n');
    paste(three.box, 'www.a.org');
    paste(three.box, 'See www.a.org');
    await waitFor(() => expect(three.edits).toHaveLength(3));
    expect(three.edits).toEqual([
      { op: 'insertLink', at: 4, text: '', url: 'https://a.org/b' },
      { op: 'insertLink', at: 4, text: 'www.a.org', url: 'https://www.a.org' },
      { op: 'pasteText', at: 4, text: 'See www.a.org' },
    ]);
  });

  it('reads through the characters that the source writes with a backslash', () => {
    const source = 'https:\\/\\/a.org ';
    const text = (text: string, start: number, exact = true) => ({ type: 'text', text, exact, marks: [], range: { start, end: start + text.length + (exact ? 0 : 1) } });
    const escaped = { source, blocks: [{ index: 0, depth: 0, kind: { type: 'paragraph' }, range: { start: 0, end: 16 }, inlines: [text('https:', 0), text('/', 6, false), text('/', 8, false), text('a.org ', 10)] }] } as unknown as EditorView;
    const b = build(escaped);
    const a = addressBefore(b.doc, toPm(b, 15))!;
    expect(a.url).toBe('https://a.org');
    expect(toSourceRange(b, a.from, a.to)).toEqual({ from: 0, to: 15 });
  });

  it('leaves the words of a link alone', () => {
    const { doc } = build(view);
    expect(addressBefore(doc, doc.content.size - 1)).toBeNull();
  });
});
