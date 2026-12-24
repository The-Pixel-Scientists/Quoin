// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Links, dressed words, and changing a footnote, link or reference that is
// in the writing already (issue #186). links-view.json is what the shell's
// mapper answers for a document with each of them.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { CitationDialog } from './CitationDialog.tsx';
import { InsertDialogs } from './InsertTools.tsx';
import type { Asking, Changing } from './InsertTools.tsx';
import { build, linkAt, toPm, toSourceRange, wordsInView } from './model.ts';
import type { Edit, EditorView, RefTarget } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import stored from './links-view.json';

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
