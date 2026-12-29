// SPDX-License-Identifier: AGPL-3.0-or-later
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { papersIn, papersOf, pieceIn } from './model.ts';
import type { EditorView } from './model.ts';
import { nameOf, pagesIn, PapersDialog } from './PapersDialog.tsx';
import { pageKey, PapersView } from './pictures.ts';
import { build } from './model.ts';

/** As `papers_markup` in the shell writes them. */
const OWN = '#for n in range(1, 4) {\n  page(margin: 0pt, columns: 1, flipped: n in (3,), header: none, footer: none, image("/assets/budget.pdf", page: n, width: 100%, height: 100%, fit: "contain", alt: "The \\"budget\\", page " + str(n)))\n}';
const TEXT = '#for n in (2, 5) {\n  image("/assets/budget.pdf", page: n, alt: "Budget, " + str(n))\n}';

const viewOf = (source: string): EditorView => ({ source, blocks: [{ index: 0, kind: { type: 'locked' }, range: { start: 0, end: new TextEncoder().encode(source).length }, depth: 0, inlines: [] }] }) as unknown as EditorView;

afterEach(cleanup);

describe('the pages of a PDF in the writing (issue #531)', () => {
  it('are read from what the shell writes, and nothing else is', () => {
    expect(papersOf(OWN)).toEqual({ path: '/assets/budget.pdf', pages: [1, 2, 3], said: 'The "budget", page ', own: true });
    expect(papersOf(TEXT)).toEqual({ path: '/assets/budget.pdf', pages: [2, 5], said: 'Budget, ', own: false });
    expect(papersOf('#for n in (2, 5) {\n  [Page #n]\n}')).toBeNull();
    expect(papersIn(viewOf(TEXT))).toHaveLength(1);
    expect(papersIn(viewOf('#for n in (1, 2) [#n]'))).toEqual([]);
  });

  it('say what they are, with the first of them drawn small', () => {
    const { doc } = build(viewOf(OWN));
    const node = doc.child(0);
    expect(node.attrs['detail']).toBe('The "budget", pages 1 to 3, each on a page of its own');
    const shown = new PapersView(node, (key) => (key === pageKey('/assets/budget.pdf', 2, true) ? { url: 'blob:2' } : undefined));
    expect([...shown.dom.querySelectorAll('img')].map((i) => i.getAttribute('src'))).toEqual([null, 'blob:2', null]);
    expect(pieceIn(viewOf(TEXT), 0)?.piece).toMatchObject({ name: 'papers', pages: [2, 5], own: false });
    const lost = new PapersView(node, () => ({ problem: 'There is no PDF at /assets/budget.pdf.' }));
    expect(lost.dom.textContent).toContain('There is no PDF');
    const many = build(viewOf(TEXT.replace('(2, 5)', 'range(1, 41)'))).doc.child(0);
    const first = new PapersView(many, () => undefined);
    expect(first.dom.querySelectorAll('img')).toHaveLength(12);
    expect(first.dom.textContent).toContain('and 28 more');
  });

  it('are chosen as people write them', () => {
    expect(pagesIn('1-3, 5', 6)).toEqual([1, 2, 3, 5]);
    expect(pagesIn('2 to 3 and 1', 6)).toEqual([2, 3, 1]);
    expect(pagesIn('3–1', 6)).toEqual([3, 2, 1]);
    for (const wrong of ['', '0', '7', '1-7', 'two', '1..3', '99999999']) expect(pagesIn(wrong, 6)).toBeNull();
    expect(nameOf('/assets/budget-paper_2.PDF')).toBe('Budget paper 2');
  });

  it('go in with those that are wider than high told apart', async () => {
    const send = vi.fn(async () => true);
    const sizesOf = async (): Promise<[number, number][]> => [[595, 842], [842, 595], [595, 842]];
    render(<PapersDialog path="assets/budget-paper.pdf" at={7} english sizesOf={sizesOf} refused={null} send={send} onClose={() => {}} />);
    const which = await waitFor(() => {
      const field = screen.getByLabelText<HTMLInputElement>(/Which pages/);
      expect(field.value).toBe('1-3');
      return field;
    });
    fireEvent.change(which, { target: { value: '1-9' } });
    expect(screen.getByText('Choose from pages 1 to 3, such as 1-3, 5.')).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Add the pages' }).disabled).toBe(true);
    fireEvent.change(which, { target: { value: '2, 3' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add the pages' }));
    expect(send).toHaveBeenCalledWith({ op: 'insertPapers', at: 7, path: 'assets/budget-paper.pdf', pages: [2, 3], wide: [2], said: 'Budget paper, page ', own: true });
  });

  it('can be changed or taken out later', async () => {
    const send = vi.fn(async () => true);
    const now = { block: 4, ...papersOf(TEXT)! };
    render(<PapersDialog path={null} at={0} now={now} english={false} sizesOf={async () => Array.from({ length: 6 }, () => [595, 842] as [number, number])} refused={null} send={send} onClose={() => {}} />);
    expect(screen.getByLabelText<HTMLInputElement>(/Which pages/).value).toBe('2, 5');
    expect(screen.getByLabelText<HTMLInputElement>(/What it is/).value).toBe('Budget');
    fireEvent.click(screen.getByLabelText(/Each on a page of its own/));
    await waitFor(() => expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled).toBe(false));
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(send).toHaveBeenLastCalledWith({ op: 'setPapers', block: 4, path: '/assets/budget.pdf', pages: [2, 5], wide: [], said: 'Budget, ', own: true });
    fireEvent.click(screen.getByRole('button', { name: 'Remove' }));
    expect(send).toHaveBeenLastCalledWith({ op: 'removePiece', block: 4 });
  });

  it('say why a PDF cannot be read', async () => {
    render(<PapersDialog path="assets/a.pdf" at={0} english sizesOf={() => Promise.reject(new Error('This PDF is locked.'))} refused={null} send={async () => true} onClose={() => {}} />);
    expect((await screen.findByRole('alert')).textContent).toBe('This PDF is locked.');
  });
});
