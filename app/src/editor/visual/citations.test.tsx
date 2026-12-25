// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Citations (issue #21): the picker, the style list and how citations read.

import { cleanup, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { describe, expect, it, vi } from 'vitest';

import { CitationDialog } from './CitationDialog.tsx';
import type { Bibliography } from './CitationDialog.tsx';
import { bibliographyCall, build } from './model.ts';
import type { Citation, Edit, EditorView, Inline } from './model.ts';

const entries: Citation[] = [
  { key: 'ada1843', title: 'Sketch of the Analytical Engine', authors: 'Lovelace et al.', year: 1843, file: 'refs.bib' },
  { key: 'turing', title: 'On Computable Numbers', authors: 'Turing', year: 1936, file: 'refs.bib' },
];
const bibliography: Bibliography = {
  entries,
  styles: [
    { name: 'apa', label: 'American Psychological Association 7th edition' },
    { name: 'ieee', label: 'IEEE' },
  ],
  problems: ['broken.bib is not BibLaTeX Quoin can read: unexpected end'],
};

function setup(props: Partial<Parameters<typeof CitationDialog>[0]> = {}, refuse: string | null = null) {
  const edits: Edit[] = [];
  const apply = vi.fn(async (e: Edit) => {
    edits.push(e);
    return refuse;
  });
  const onClose = vi.fn();
  render(<CitationDialog open at={12} bibliography={bibliography} call={{ call: { start: 40, end: 66 }, style: null }} apply={apply} onClose={onClose} {...props} />);
  return { edits, onClose, user: userEvent.setup() };
}

describe('the citation picker (issue #21)', () => {
  it('finds an entry by author, title or year and cites it by key', async () => {
    const { edits, onClose, user } = setup();
    const dialog = screen.getByRole('dialog', { name: 'Add a citation' });
    expect(screen.getAllByRole('radio').map((r) => r.closest('label')!.textContent)).toEqual([
      'Lovelace et al. 1843Sketch of the Analytical Engine@ada1843',
      'Turing 1936On Computable Numbers@turing',
    ]);
    await user.type(screen.getByRole('searchbox', { name: 'Find' }), 'computable{Enter}');
    await waitFor(() => expect(edits).toEqual([{ op: 'insertReference', at: 12, label: 'turing' }]));
    expect(onClose).toHaveBeenCalled();
    expect(screen.getByText(/broken\.bib is not BibLaTeX/)).toBeTruthy();
    const result = await axe.run(dialog);
    expect(result.violations.map((v) => v.id)).toEqual([]);
  });

  it('gives the page, and changes or takes it away on its own', async () => {
    const page = () => screen.getByRole('textbox', { name: /^Page or part/ }) as HTMLInputElement;
    const { edits, user } = setup();
    await user.type(page(), ' p. 14 {Enter}');
    await waitFor(() => expect(edits).toEqual([{ op: 'insertReference', at: 12, label: 'ada1843', words: 'p. 14' }]));
    cleanup();
    const change = { from: 3, to: 19, now: 'turing', words: 'p. 14' };
    const needs = vi.fn(async () => ({ add: 'refs.bib', holder: null }));
    const again = setup({ change, needs });
    expect(page().value).toBe('p. 14');
    await user.click(screen.getByRole('button', { name: 'Save citation' }));
    expect(again.onClose).toHaveBeenCalled();
    expect(again.edits).toEqual([]);
    await user.clear(page());
    await user.click(screen.getByRole('button', { name: 'Save citation' }));
    // The entry is the one it had, so nothing is asked about its file.
    await waitFor(() => expect(again.edits).toEqual([{ op: 'pointReference', from: 3, to: 19, label: 'turing', words: '' }]));
    expect(needs).not.toHaveBeenCalled();
  });

  it('shows the page in the writing, however it is written', () => {
    const range = { start: 0, end: 1 };
    const inlines: Inline[] = [
      { type: 'ref', target: 'turing', words: 'p. 14', range },
      { type: 'call', name: 'cite', marks: [], range, args: [{ type: 'value', name: null, source: '<turing>', range }, { type: 'value', name: 'supplement', source: '"ch. 3"', range }] },
      { type: 'call', name: 'ref', marks: [], range, args: [{ type: 'value', name: null, source: '<turing>', range }, { type: 'content', name: 'supplement', range, inlines: [{ type: 'text', text: 'p. 2', range, exact: true, marks: [] }] }] },
      { type: 'call', name: 'cite', marks: [], range, args: [{ type: 'value', name: null, source: '<turing>', range }, { type: 'value', name: 'form', source: '"year"', range }] },
      { type: 'call', name: 'cite', marks: [], range, args: [{ type: 'value', name: null, source: '<turing>', range }, { type: 'value', name: 'form', source: '"prose"', range }, { type: 'value', name: 'supplement', source: '"p. 5"', range }] },
    ];
    const { doc } = build({ source: 'x', blocks: [{ index: 0, kind: { type: 'paragraph' }, range, depth: 0, inlines }] }, entries);
    const chips: unknown[] = [];
    doc.descendants((n) => void (n.type.name === 'chip' && chips.push([n.attrs['label'], n.attrs['words'], n.attrs['kind']])));
    expect(chips).toEqual([
      ['Turing 1936, p. 14', 'p. 14', 'cite'],
      ['Turing 1936, ch. 3', 'ch. 3', 'cite'],
      ['Turing 1936, p. 2', 'p. 2', 'cite'],
      ['1936', null, 'cite'],
      ['Turing (1936, p. 5)', 'p. 5', 'cite'],
    ]);
  });

  it('changes the style on the bibliography call, as a string', async () => {
    const { edits, onClose, user } = setup();
    const style = screen.getByRole('combobox', { name: 'Citation style for this document' }) as HTMLSelectElement;
    expect(style.value).toBe('');
    await user.selectOptions(style, 'American Psychological Association 7th edition');
    await waitFor(() => expect(edits).toEqual([{ op: 'setArg', from: 40, to: 66, name: 'style', value: '"apa"' }]));
    expect(screen.getByRole('status').textContent).toBe('Style changed. The page redraws in it.');
    expect(onClose).not.toHaveBeenCalled();
  });

  it('says what to do with no entries or no bibliography list', () => {
    setup({ bibliography: { entries: [], styles: bibliography.styles, problems: [] }, call: null });
    expect(screen.getByText(/Add a \.bib or \.yml bibliography file/)).toBeTruthy();
    expect(screen.getByText(/This file has no bibliography list/)).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Add citation' }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe('citing with the list of references seen to (issue #187)', () => {
  it('has a document with none read the file the entry is in', async () => {
    const { edits, user } = setup({ call: null, file: 'main.typ', needs: async () => ({ add: 'refs.bib', holder: null }) });
    await user.click(screen.getByRole('button', { name: 'Add citation' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'insertReference', at: 12, label: 'ada1843', file: 'refs.bib' }]));
  });

  it('asks with every file that has the entry, and adds none when one is read', async () => {
    const twice = { ...bibliography, entries: ['refs-2.bib', 'refs.bib'].map((f) => ({ ...bibliography.entries[0]!, file: f })) };
    const needs = vi.fn(async () => ({ add: null, holder: null }));
    const { edits, user } = setup({ bibliography: twice, file: 'main.typ', needs });
    await user.click(screen.getByRole('button', { name: 'Add citation' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'insertReference', at: 12, label: 'ada1843' }]));
    expect(needs).toHaveBeenCalledWith('main.typ', ['refs-2.bib', 'refs.bib']);
  });

  it('leaves a list in another part of the document alone, and says what is missing there', async () => {
    const say = vi.fn();
    const { edits, onClose, user } = setup({ call: null, file: 'one.typ', say, needs: async () => ({ add: 'refs.bib', holder: 'main.typ' }) });
    await user.click(screen.getByRole('button', { name: 'Add citation' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'insertReference', at: 12, label: 'ada1843' }]));
    expect(say).toHaveBeenCalledWith('Add "/refs.bib" to the bibliography in main.typ, so that the citation finds its entry.');
    expect(onClose).toHaveBeenCalled();
  });

  it('takes a file from the dialog, for those who cannot drop one', async () => {
    const addFile = vi.fn(async () => true);
    const { user } = setup({ bibliography: { entries: [], styles: [], problems: [] }, addFile });
    await user.click(screen.getByRole('button', { name: 'Add a file' }));
    expect(addFile).toHaveBeenCalled();
  });
});

describe('citations in the visual editor', () => {
  const view: EditorView = {
    source: 'See @turing and #cite(<ada1843>).\n\n#bibliography("refs.bib", style: "apa")\n',
    blocks: [
      {
        index: 0,
        kind: { type: 'paragraph' },
        range: { start: 0, end: 33 },
        depth: 0,
        inlines: [
          { type: 'text', text: 'See ', range: { start: 0, end: 4 }, exact: true, marks: [] },
          { type: 'ref', target: 'turing', range: { start: 4, end: 11 } },
          { type: 'text', text: ' and ', range: { start: 11, end: 16 }, exact: true, marks: [] },
          { type: 'call', name: 'cite', args: [{ type: 'value', name: null, source: '<ada1843>', range: { start: 22, end: 31 } }], range: { start: 16, end: 32 }, marks: [] },
          { type: 'text', text: '.', range: { start: 32, end: 33 }, exact: true, marks: [] },
        ],
      },
      { index: 1, kind: { type: 'break' }, range: { start: 33, end: 35 }, depth: 0, inlines: [] },
      {
        index: 2,
        kind: { type: 'paragraph' },
        range: { start: 35, end: 74 },
        depth: 0,
        inlines: [
          {
            type: 'call',
            name: 'bibliography',
            args: [
              { type: 'value', name: null, source: '"refs.bib"', range: { start: 49, end: 59 } },
              { type: 'value', name: 'style', source: '"apa"', range: { start: 68, end: 73 } },
            ],
            range: { start: 35, end: 74 },
            marks: [],
          },
        ],
      },
    ],
  };

  it('reads as authors and year when the entry is known', () => {
    const chips: string[] = [];
    build(view, entries).doc.descendants((n) => {
      if (n.type.name === 'chip') chips.push(`${n.attrs['kind'] as string}:${n.attrs['label'] as string}`);
    });
    expect(chips).toEqual(['cite:Turing 1936', 'cite:Lovelace et al. 1843', 'call:Bibliography']);
    const bare: string[] = [];
    build(view).doc.descendants((n) => {
      if (n.type.name === 'chip') bare.push(`${n.attrs['kind'] as string}:${n.attrs['label'] as string}`);
    });
    expect(bare).toEqual(['ref:@turing', 'cite:@ada1843', 'call:Bibliography']);
  });

  it('finds the bibliography call and its style', () => {
    expect(bibliographyCall(view)).toEqual({ call: { start: 35, end: 74 }, style: 'apa' });
  });
});
