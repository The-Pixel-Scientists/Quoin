// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What goes on the clipboard, and what of it comes back.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { Fragment } from 'prosemirror-model';
import type { Node as PMNode } from 'prosemirror-model';
import { NodeSelection } from 'prosemirror-state';
import { EditorView as PMView } from 'prosemirror-view';
import { createRef } from 'react';
import { afterEach, expect, it, vi } from 'vitest';

import { readClipboard, readCopied } from './clipboard.ts';
import { Copier, copiedText } from './copied.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import type { Edit, EditorView } from './model.ts';
import { build, schema } from './model.ts';
import links from './links-view.json';
import quotes from './quotes-view.json';
import rows from './rows-view.json';
import sample from './sample-view.json';

afterEach(() => vi.restoreAllMocks());

const htmlOf = (view: unknown) => {
  const { doc } = build(view as EditorView);
  const out = document.createElement('div');
  out.append(new Copier((p) => (p.attrs['path'] === 'a.png' ? 'data:image/png;base64,AA==' : null)).serializeFragment(doc.content));
  return out;
};

it('gives other programs lists, links, pictures and notes, without what Quoin says about them', () => {
  const html = htmlOf(sample);
  expect(html.querySelector('ul > li')!.innerHTML).toBe('one<ul class="q-block"><li>two</li></ul>');
  expect([...html.querySelectorAll('ol > li')].map((li) => li.textContent)).toEqual(['first', 'second']);
  expect(html.querySelector('.q-picture img')!.getAttribute('src')).toMatch(/^data:/);
  expect(html.querySelector('.q-notes')!.textContent).toBe('1 A note.');
  expect(html.textContent).not.toMatch(/alt text|page\(margin|margin:/i);
  expect(html.querySelector('button')).toBeNull();
  // One to a place in the document is only its words.
  expect([...new Set([...htmlOf(links).querySelectorAll('a')].map((a) => a.href))]).toEqual(['https://a.org/', 'https://b.org/', 'https://c.org/']);
  expect(htmlOf(quotes).querySelector('blockquote')!.children).toHaveLength(3);
});

it('gives them equations, charts, sources and the lines of a table (issue #560)', () => {
  const chip = (attrs: Record<string, unknown>) => schema.nodes['chip']!.create(attrs);
  const equation = (mathml: string) => chip({ kind: 'math', label: '$ d = v $', ownLine: true, drawn: { svg: '', width: 1, height: 1, below: 0, mathml } });
  const cell = (words: string, more = {}) => schema.nodes['cell']!.create(more, schema.text(words));
  const table = (lines: string, ...rows: PMNode[][]) => schema.nodes['table']!.create({ lines }, rows.map((r) => schema.nodes['row']!.create(null, r)));
  const paragraph = (...of: (string | PMNode)[]) => schema.nodes['paragraph']!.create(null, of.map((o) => (typeof o === 'string' ? schema.text(o) : o)));
  const sources = chip({ kind: 'call', label: 'Sources', lines: JSON.stringify([{ level: 1, number: '[1]', words: 'Lee, Tides.', page: '' }]) });
  const untitled = chip({ ...sources.attrs, note: 'none' });
  const out = document.createElement('div');
  const made = new Copier(undefined, (svg) => (svg === '<svg/>' ? { src: 'data:image/png;base64,iVBORw0KGgo=', width: 300 } : null));
  const all = [
    paragraph('Before', equation('<math style="display: block math" onclick="x"><mi>d</mi><mo>=</mo><mi>v</mi></math>'), 'after it.'),
    paragraph(equation('<math><mi><img src="x"></mi></math>')),
    schema.nodes['data']!.create({ svg: '<svg/>', alt: 'Tides by port', words: '0 10 20' }),
    table('across', [cell('Port', { header: true }), cell('Metres', { header: true, side: 'right' })], [cell('Hull', { behind: '#102030' }), cell('7')]),
    paragraph(sources),
    paragraph(untitled),
  ];
  out.append(made.serializeFragment(Fragment.from(all)));
  expect([...out.children].map((c) => c.tagName)).toEqual(['P', 'P', 'P', 'P', 'P', 'TABLE', 'H1', 'P', 'P']);
  expect(out.children[1]!.innerHTML).toBe('<span class="q-chip q-chip-math" contenteditable="false" data-math="$ d = v $"><math xmlns="http://www.w3.org/1998/Math/MathML" display="block"><mi>d</mi><mo>=</mo><mi>v</mi></math></span>');
  // Only maths goes out as MathML.
  expect(out.children[3]!.innerHTML).toBe('<span class="q-chip q-chip-math" contenteditable="false">$ d = v $</span>');
  expect(out.children[4]!.querySelector('img')!.outerHTML).toBe('<img src="data:image/png;base64,iVBORw0KGgo=" width="300" alt="Tides by port">');
  const cells = [...out.querySelectorAll<HTMLElement>('th, td')];
  expect(cells.map((c) => [c.style.borderTopWidth, c.style.borderBottomWidth, c.style.borderLeftWidth])).toEqual([['0.75pt', '0.75pt', ''], ['0.75pt', '0.75pt', ''], ['', '0.75pt', ''], ['', '0.75pt', '']]);
  expect([cells[1]!.style.textAlign, cells[2]!.style.color, out.innerHTML.includes('data-lines')]).toEqual(['right', 'white', false]);
  expect([...out.children].slice(6).map((c) => c.textContent)).toEqual(['Sources', 'Lee, Tides.', 'Lee, Tides.']);

  // In another of Quoin's documents an equation is what was written, and a chart is a picture.
  const back = readCopied(out.innerHTML);
  expect(back.blocks!.slice(0, 4)).toEqual([
    { type: 'paragraph', runs: [{ text: 'Before' }] },
    { type: 'paragraph', runs: [{ math: '$ d = v $' }] },
    { type: 'paragraph', runs: [{ text: 'after it.' }] },
    { type: 'paragraph', runs: [{ math: '$ d = v $' }] },
  ]);
  expect(back.blocks![4]).toEqual({ type: 'picture', path: '', file: 0, alt: 'Tides by port', width: 7.94 });
  expect(back.files).toHaveLength(1);
});

it('is read back by Quoin as it was', () => {
  const blocks = readClipboard(htmlOf(sample).innerHTML)!;
  expect(blocks.filter((b) => b.type === 'list')).toEqual([
    { type: 'list', items: [[{ type: 'paragraph', runs: [{ text: 'one' }] }, { type: 'list', items: [[{ type: 'paragraph', runs: [{ text: 'two' }] }]] }]] },
    { type: 'list', start: 1, items: [[{ type: 'paragraph', runs: [{ text: 'first' }] }], [{ type: 'paragraph', runs: [{ text: 'second' }] }]] },
  ]);
  // The notes under it are in the words already.
  expect(JSON.stringify(blocks).match(/A note/g)).toHaveLength(1);
});

it('has a line for each item in plain words, and none for one item alone', () => {
  const { doc } = build(sample as EditorView);
  const whole = copiedText(doc.slice(0, doc.content.size));
  expect(whole).toContain('\n\n- one\n  - two\n1. first\n2. second\n\n');
  const at = build(sample as EditorView).blocks.find((b) => b.kind.type === 'list_item')!;
  expect(copiedText(doc.slice(at.pmFrom, at.pmTo))).toBe('one');
});

function open(shown: unknown = sample) {
  const view = { ...(shown as EditorView) };
  let pm!: PMView;
  const edits: Edit[] = [];
  const said = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  // The editor keeps its view to itself.
  const { updateState } = PMView.prototype;
  vi.spyOn(PMView.prototype, 'updateState').mockImplementation(function (this: PMView, state) {
    pm = this;
    updateState.call(this, state);
  });
  let no = '';
  const send = async (e: Edit) => {
    edits.push(e);
    if (e.op === no) throw new Error(`No ${no}.`);
    return view;
  };
  render(<VisualEditor ref={ref} file="main.typ" view={view} send={send} onView={() => {}} onRefused={said} />);
  const box = screen.getByRole('textbox');
  act(() => ref.current!.reveal(0));
  const clip = (type: 'cut' | 'copy' | 'paste', data: Record<string, string> = {}) => {
    const clipboardData = { getData: (k: string) => data[k] ?? '', setData: (k: string, v: string) => (data[k] = v), clearData: () => {}, items: [], files: [], types: Object.keys(data) };
    fireEvent(box, Object.assign(new Event(type, { bubbles: true, cancelable: true }), { clipboardData }));
    return data;
  };
  return { state: () => pm.state, apply: (e: Edit) => act(async () => void (await ref.current!.apply(e))), refuse: (op: string) => (no = op), edits, said, box, clip, view, choose: (pos: number) => act(() => pm.dispatch(pm.state.tr.setSelection(NodeSelection.create(pm.state.doc, pos)))) };
}

it('takes only the chosen picture out of a row (issue #370)', async () => {
  const at = open(rows);
  let high = 0;
  at.state().doc.descendants((node, pos) => void (node.attrs['path'] === 'high.png' && (high = pos)));
  at.choose(high);
  const data = at.clip('cut');
  const from = at.view.source.indexOf('image("high.png")');
  await waitFor(() => expect(at.edits.at(-1)).toEqual({ op: 'changeRow', from, to: from + 'image("high.png")'.length, change: 'remove' }));
  at.clip('paste', data);
  // It goes under the row, and is all there.
  await waitFor(() => expect(at.edits.at(-1)).toMatchObject({ op: 'pasteHeld', at: at.view.source.indexOf('\n\n#figure(image("tide') }));
  const last = at.edits.at(-1)!;
  expect(last.op === 'pasteHeld' && last.held.source).toMatch(/^#figure\([^<]*caption: \[High \*water\*\],\s+\)$/);
});

it('still has the picture chosen once its size has changed, or stays near where it was', async () => {
  const at = open();
  let picture = -1;
  at.state().doc.descendants((n, pos) => void (n.type.name === 'picture' && (picture = pos)));
  at.choose(picture);
  await at.apply({ op: 'setPicture', from: 0, to: 1, width: '50%' });
  expect(at.state().selection.toJSON()).toEqual({ type: 'node', anchor: picture });
  // With no picture left, the cursor is where it was and not at the top.
  at.view.blocks = at.view.blocks.filter((b) => !JSON.stringify(b).includes('"image"'));
  await at.apply({ op: 'setPicture', from: 0, to: 1, width: '50%' });
  expect(at.state().selection.from).toBeGreaterThan(10);
});

it('cuts and pastes pictures and Typst whole, by a number and not what the clipboard says', async () => {
  const at = open();
  at.box.focus();
  getSelection()!.selectAllChildren(at.box);
  fireEvent(document, new Event('selectionchange'));
  const data = at.clip('cut');
  await waitFor(() => expect(at.edits.map((e) => e.op)).toEqual(['canPaste', 'deleteRange']));
  expect(at.said).not.toHaveBeenCalled();
  expect(data['text/html']).not.toContain('image(');
  at.clip('paste', data);
  await waitFor(() => expect(at.edits.at(-1)).toMatchObject({ op: 'pasteHeld', held: { from: expect.any(Number) } }));
  const last = at.edits.at(-1)!;
  expect(last.op === 'pasteHeld' && last.held.source).toContain('#figure(image("a.png")');
  // What is dragged after it is something else.
  expect(data['text/html']).toContain('data-quoin="');
  const dragged = document.createElement('div');
  dragged.append(new Copier().serializeFragment(build(at.view).doc.content));
  expect(dragged.querySelector('[data-quoin]')).toBeNull();
  // A photograph is too much to read, and not needed for it.
  at.clip('paste', { ...data, 'text/html': `${data['text/html']!}<img src="data:image/png;base64,${'A'.repeat(4_500_000)}">` });
  await waitFor(() => expect(at.edits.filter((e) => e.op === 'pasteHeld')).toHaveLength(2));
  // Where it does not fit its words go in, and Quoin says so.
  at.refuse('pasteHeld');
  at.clip('paste', data);
  await waitFor(() => expect(at.said).toHaveBeenCalledWith('No pasteHeld.'));
  expect(at.edits.at(-1)!.op).toBe('pasteRich');
  // Somebody else's page with a number of its own is only words.
  at.clip('paste', { ...data, 'text/html': data['text/html']!.replace(/data-quoin="[^"]*"/, 'data-quoin="1"') });
  await waitFor(() => expect(at.edits.at(-1)!.op).toBe('pasteRich'));
});

it('cuts nothing that could not be pasted whole', async () => {
  const at = open();
  at.refuse('canPaste');
  at.box.focus();
  getSelection()!.selectAllChildren(at.box);
  fireEvent(document, new Event('selectionchange'));
  at.clip('cut');
  await waitFor(() => expect(at.said).toHaveBeenCalledWith('No canPaste.'));
  expect(at.edits).toHaveLength(1);
});

it('takes out a picture or a table that is chosen, with its caption and name', async () => {
  const at = open();
  const figures: number[] = [];
  const { doc } = build(at.view);
  doc.descendants((node, pos) => void (node.type.name === 'figure' && figures.push(pos)));
  // The picture itself, as a click chooses it, and then the whole of the table.
  at.choose(figures[0]! + 1);
  fireEvent.keyDown(at.box, { key: 'Delete' });
  await waitFor(() => expect(at.edits).toHaveLength(1));
  await new Promise((r) => setTimeout(r, 10));
  at.choose(figures[1]!);
  fireEvent.keyDown(at.box, { key: 'Backspace' });
  await waitFor(() => expect(at.edits).toHaveLength(2));
  const taken = at.edits.map((e) => (e.op === 'removePiece' ? at.view.blocks.find((b) => b.index === e.block)!.range : null));
  expect(taken.map((r) => r && new TextDecoder().decode(new TextEncoder().encode(at.view.source).slice(r.start, r.end)))).toEqual([expect.stringMatching(/^#figure\(image.* <dot>$/), expect.stringMatching(/^#table\(columns.*\)$/)]);
});
