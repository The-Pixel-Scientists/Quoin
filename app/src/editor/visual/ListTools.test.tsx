// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { ListTools } from './ListTools.tsx';
import { countingOf } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import sample from './sample-view.json';

const view = sample as EditorView;

describe('how a numbered list counts (issue #257)', () => {
  it('shows how it counts now and sends what is chosen', () => {
    const choose = vi.fn();
    const { rerender } = render(<ListTools form="1." choose={choose} />);
    const select = screen.getByLabelText<HTMLSelectElement>('How the list counts');
    expect(select.selectedOptions[0]!.textContent).toBe('1. 2. 3.');
    fireEvent.change(select, { target: { value: '(i)' } });
    expect(choose).toHaveBeenCalledWith('(i)');
    // One made by hand in the Typst is offered too.
    rerender(<ListTools form="[A]" choose={choose} />);
    expect(select.selectedOptions[0]!.textContent).toBe('[A] [B] [C]');
  });

  it('asks the shell about the list the cursor is in, and no other', async () => {
    const edits: Edit[] = [];
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="a.typ" view={view} send={async (e) => (edits.push(e), view)} onView={() => {}} onRefused={() => {}} onPlace={() => {}} />);
    const item = view.blocks.find((b) => b.kind.type === 'enum_item')!;
    expect(countingOf(view, item.index)).toBe('1.');
    expect(countingOf(view, view.blocks.find((b) => b.kind.type === 'list_item')!.index)).toBeNull();
    act(() => ref.current!.reveal(0));
    await act(async () => ref.current!.setCounting('(a)'));
    act(() => ref.current!.reveal(item.range.end));
    act(() => ref.current!.setCounting('(a)'));
    await waitFor(() => expect(edits).toEqual([{ op: 'setCounting', block: item.index, sign: 'a', before: '(', after: ')', at: item.range.end }]));
  });
});
