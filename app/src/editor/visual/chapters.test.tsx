// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Chapters: files of their own that the document takes in (issue #207).

import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { chapterFile, chaptersIn, describeLocked, fileFrom, letteredAt } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { ChapterDialog } from './PageTools.tsx';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const source = 'Où?\n\n#include "chapters/one.typ"\n\nEnd.\n';
const at = (words: string) => new TextEncoder().encode(source.slice(0, source.indexOf(words))).length;
const paragraph = (index: number, words: string) => {
  const range = { start: at(words), end: at(words) + new TextEncoder().encode(words).length };
  return { index, kind: { type: 'paragraph' }, range, inlines: [{ type: 'text', text: words, exact: true, marks: [], range }] };
};
const view = {
  source,
  blocks: [paragraph(0, 'Où?'), { index: 2, kind: { type: 'locked' }, range: { start: at('#include'), end: at('\n\nEnd') }, inlines: [] }, paragraph(4, 'End.')],
} as unknown as EditorView;

describe('chapters (issue #207)', () => {
  it('are blocks that only take in a file', () => {
    expect([...chaptersIn(view)]).toEqual([[2, 'chapters/one.typ']]);
    expect(chapterFile('#include "a \\"b\\".typ";\n')).toBe('a "b".typ');
    for (const other of ['#include "a" + ".typ"', '#import "a.typ"', '#include "a.typ" #include "b.typ"', '#include path']) expect(chapterFile(other)).toBeNull();
    expect(fileFrom('chapters/one.typ', 'two.typ')).toBe('chapters/two.typ');
    expect(fileFrom('chapters/one.typ', '../a/./b.typ')).toBe('a/b.typ');
    expect(fileFrom('chapters/one.typ', '/main.typ')).toBe('main.typ');
    expect(fileFrom('main.typ', '../out.typ')).toBeNull();
  });

  it('say what they are called, open with a click and go with two presses', async () => {
    const edits: Edit[] = [];
    const onPiece = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    const editor = (names: [string, string][]) => <VisualEditor ref={ref} file="main.typ" view={view} chapters={new Map(names)} send={async (e) => (edits.push(e), view)} onView={() => {}} onRefused={() => {}} onPiece={onPiece} />;
    const { container, rerender } = render(editor([]));
    const box = () => container.querySelector('.q-piece-chapter')!;
    expect(box().textContent).toBe('Chapterchapters/one.typ');
    rerender(editor([['chapters/one.typ', 'The old harbour']]));
    expect(box().textContent).toBe('ChapterThe old harbour');
    const text = within(container).getByRole('textbox');
    act(() => ref.current!.reveal(at('End.')));
    fireEvent.keyDown(text, { key: 'Backspace' });
    await waitFor(() => expect(box().classList.contains('ProseMirror-selectednode')).toBe(true));
    expect(edits).toEqual([]);
    fireEvent.keyDown(text, { key: 'Enter' });
    expect(onPiece).toHaveBeenCalledWith(2);
    fireEvent.keyDown(text, { key: 'Delete' });
    await waitFor(() => expect(edits).toEqual([{ op: 'removePiece', block: 2 }]));
  });

  it('are added by name, or from the files that are here', async () => {
    const user = userEvent.setup();
    const sent: Edit[] = [];
    render(<ChapterDialog at={7} here={[{ file: 'chapters/two.typ', title: 'Two' }, { file: 'notes.typ', title: null }]} refused={null} send={async (e) => void sent.push(e)} onClose={() => {}} />);
    const add = screen.getByRole('button', { name: 'Add chapter' }) as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    await user.type(screen.getByRole('textbox', { name: /^Name/ }), ' Tides {Enter}');
    expect(sent).toEqual([{ op: 'addChapter', at: 7, chapter: 'Tides', new: true }]);
    await user.selectOptions(screen.getByRole('combobox', { name: 'Which chapter' }), 'Two (chapters/two.typ)');
    expect(screen.queryByRole('textbox')).toBeNull();
    await user.click(add);
    expect(sent[1]).toEqual({ op: 'addChapter', at: 7, chapter: 'chapters/two.typ', new: false });
    await user.click(screen.getByRole('checkbox', { name: /^It is an appendix/ }));
    await user.click(add);
    expect(sent[2]).toEqual({ op: 'addChapter', at: 7, chapter: 'chapters/two.typ', new: false, appendix: true });
    // The letters would stop at the end of a chapter's own file.
    cleanup();
    render(<ChapterDialog at={7} main={false} here={[]} refused={null} send={async () => {}} onClose={() => {}} />);
    expect(screen.queryByRole('checkbox')).toBeNull();
  });

  it('knows where the appendices start', () => {
    const start = '#set heading(numbering: "A.1", supplement: [Appendix])';
    const source = `Café.\n\n${start}\n`;
    const from = new TextEncoder().encode('Café.\n\n').length;
    const book = { source, blocks: [{ index: 0, kind: { type: 'locked' }, range: { start: from, end: from + start.length }, inlines: [] }] } as unknown as Parameters<typeof letteredAt>[0];
    expect([letteredAt(book, 0), letteredAt(book, from + start.length)]).toEqual([false, true]);
    expect(describeLocked(start)).toBe('Appendices start here, with letters');
    expect(describeLocked('#counter(heading).update(0)')).toBe('Heading numbers start again');
  });
});
