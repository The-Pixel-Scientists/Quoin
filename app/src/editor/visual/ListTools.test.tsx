// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { ListTools, NumberDialog } from './ListTools.tsx';
import { countingOf } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import sample from './sample-view.json';

const view = sample as EditorView;

describe('how a numbered list counts (issue #257)', () => {
  it('shows how it counts now and sends what is chosen', () => {
    const choose = vi.fn();
    const startFrom = vi.fn();
    const { rerender } = render(<ListTools form="1." choose={choose} startFrom={startFrom} />);
    const select = screen.getByLabelText<HTMLSelectElement>('How the list counts');
    expect(select.selectedOptions[0]!.textContent).toBe('1. 2. 3.');
    fireEvent.change(select, { target: { value: '(i)' } });
    expect(choose).toHaveBeenCalledWith('(i)');
    // One made by hand in the Typst is offered too.
    rerender(<ListTools form="[A]" choose={choose} startFrom={startFrom} />);
    expect(select.selectedOptions[0]!.textContent).toBe('[A] [B] [C]');
    fireEvent.change(select, { target: { value: 'from' } });
    expect(startFrom).toHaveBeenCalledOnce();
    expect(choose).toHaveBeenCalledOnce();
  });

  it('asks the shell about the list the cursor is in, and no other', async () => {
    const edits: Edit[] = [];
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="a.typ" view={view} send={async (e) => (edits.push(e), view)} onView={() => {}} onRefused={() => {}} onPlace={() => {}} />);
    const item = view.blocks.find((b) => b.kind.type === 'enum_item')!;
    expect(countingOf(view, item.index)?.form).toBe('1.');
    expect(countingOf(view, view.blocks.find((b) => b.kind.type === 'list_item')!.index)).toBeNull();
    act(() => ref.current!.reveal(0));
    await act(async () => ref.current!.setCounting('(a)'));
    act(() => ref.current!.reveal(item.range.end));
    act(() => ref.current!.setCounting('(a)'));
    await waitFor(() => expect(edits).toEqual([{ op: 'setCounting', block: item.index, sign: 'a', before: '(', after: ')', at: item.range.end }]));
  });

  it('has an item count from another number, and shows what that looks like', async () => {
    const apply = vi.fn(async (): Promise<string | null> => null);
    const onClose = vi.fn();
    const counted = { number: 2, as: (n: number) => `(${String.fromCharCode(96 + n)})`, shown: '(b)', form: '(a)' };
    render(<NumberDialog open at={{ from: 7, to: 7, block: 3 }} counted={counted} apply={apply} onClose={onClose} />);
    const number = screen.getByLabelText<HTMLInputElement>('Number of this item');
    expect(number.value).toBe('2');
    const set = screen.getByRole<HTMLButtonElement>('button', { name: 'Set the number' });
    for (const not of ['', '-1', '2.5', '10000']) {
      fireEvent.change(number, { target: { value: not } });
      expect(set.disabled).toBe(true);
    }
    fireEvent.change(number, { target: { value: '5' } });
    expect(screen.getByText('It shows as (e)')).toBeTruthy();
    fireEvent.submit(number.form!);
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(apply).toHaveBeenCalledWith({ op: 'setNumber', block: 3, number: 5, at: 7 });
  });
});
