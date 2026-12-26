// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Pictures in the items of a list, in cells and on a line of words (issue
// #420). steps-view.json is what the shell's mapper answers.

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { CaptionDialog, ChangePictureDialog } from './FigureTools.tsx';
import { build } from './model.ts';
import type { Edit, EditorView, Picture } from './model.ts';
import steps from './steps-view.json';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const view = steps as EditorView;

function open() {
  const edits: Edit[] = [];
  const onAlt = vi.fn();
  const ref = createRef<VisualEditorHandle>();
  render(
    <VisualEditor
      ref={ref}
      file="main.typ"
      view={view}
      send={async (e) => {
        edits.push(e);
        return view;
      }}
      onView={() => {}}
      onRefused={vi.fn()}
      onAlt={onAlt}
      printed={{ references: new Map(), headings: [], figures: ['Figure 1:', 'Figure 2:'], equations: [] }}
    />,
  );
  const box = screen.getByRole('textbox');
  const picture = (file: string) => [...box.querySelectorAll<HTMLElement>('.q-picture')].find((p) => p.textContent.includes(file))!;
  return { edits, onAlt, editor: ref.current!, box, picture };
}

const pictures = build(view).pictures;
const of = (path: string): Picture => pictures.find((p) => p.path === path)!;

describe('pictures among words (issue #420)', () => {
  it('are shown where they are, each with its caption', () => {
    const { box, picture } = open();
    const items = [...box.querySelectorAll<HTMLElement>('.q-item')];
    expect(items.map((i) => i.dataset['number'])).toEqual(['1.', '2.', '3.', '4.', '5.']);
    const held = items.map((i) => [...i.querySelectorAll('.q-picture-file')].map((f) => f.textContent));
    expect(held).toEqual([['page.png'], [], ['times.png'], ['pay.png'], ['tick.png', 'out.png']]);
    expect(picture('pay.png').querySelector('.q-shot-caption')!.textContent).toMatch(/What you see$/);
    expect(picture('tick.png').classList.contains('q-shot-within')).toBe(true);
    const cells = [...box.querySelectorAll('.q-cell')].map((c) => c.querySelector('.q-picture-file')?.textContent);
    expect(cells).toEqual([undefined, 'boat.png', 'sail.png', undefined]);
  });

  it('are among those that need alt text', () => {
    expect(pictures.filter((p) => !p.alt).map((p) => p.path)).toEqual(['times.png', 'tick.png', 'out.png', 'sail.png']);
  });

  it('offer a caption, unless it has more in it than words', () => {
    const { onAlt, picture } = open();
    fireEvent.click(within(picture('page.png')).getByText('Add a caption'));
    expect(onAlt).toHaveBeenLastCalledWith(expect.objectContaining({ path: 'page.png', caption: '' }), 'caption');
    fireEvent.click(within(picture('pay.png')).getByText('Change caption'));
    expect(onAlt).toHaveBeenLastCalledWith(expect.objectContaining({ path: 'pay.png', caption: 'What you see' }), 'caption');
    expect(within(picture('out.png')).queryByText(/caption/)).toBeNull();
  });

  it('go as a whole when one is chosen and deleted', async () => {
    const { edits, editor, box } = open();
    act(() => editor.reveal(of('page.png').call.start));
    expect(editor.picture()?.path).toBe('page.png');
    fireEvent.keyDown(box, { key: 'Delete' });
    const from = view.source.indexOf('#figure(');
    await waitFor(() => expect(edits).toEqual([expect.objectContaining({ op: 'deleteRange', from, to: view.source.indexOf(')\n+ Choose') + 1 })]));
  });

  it('are chosen by the first Backspace after one, and go with the second', async () => {
    const { edits, editor, box } = open();
    act(() => editor.reveal(view.source.indexOf(')\n+ Choose') + 1));
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(editor.picture()?.path).toBe('page.png'));
    expect(edits).toEqual([]);
    fireEvent.keyDown(box, { key: 'Backspace' });
    await waitFor(() => expect(edits).toEqual([expect.objectContaining({ op: 'deleteRange', from: view.source.indexOf('#figure(') })]));
  });

  it('get their caption from a dialog, which can take it off too', async () => {
    const user = userEvent.setup();
    const apply = vi.fn(async () => null);
    const onClose = vi.fn();
    const { rerender } = render(<CaptionDialog picture={of('page.png')} apply={apply} onClose={onClose} />);
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Save caption' }).disabled).toBe(true);
    await user.type(screen.getByLabelText('Caption'), 'The page{Enter}');
    const at = ({ call }: Picture) => ({ from: call.start, to: call.end });
    expect(apply).toHaveBeenLastCalledWith({ op: 'setCaption', ...at(of('page.png')), text: 'The page' });
    expect(onClose).toHaveBeenCalledTimes(1);
    rerender(<CaptionDialog picture={of('pay.png')} apply={apply} onClose={onClose} />);
    await user.clear(screen.getByLabelText('Caption'));
    await user.click(screen.getByRole('button', { name: 'Save caption' }));
    expect(apply).toHaveBeenLastCalledWith({ op: 'setCaption', ...at(of('pay.png')), text: '' });
  });

  it('have no side to stand at on a line of words', () => {
    const { rerender } = render(<ChangePictureDialog picture={of('tick.png')} at="size" apply={vi.fn()} onClose={vi.fn()} />);
    expect(screen.getByLabelText<HTMLInputElement>('Width in centimetres').value).toBe('0.5');
    expect(screen.queryByText(/narrower than the text|stands in the middle/)).toBeNull();
    rerender(<ChangePictureDialog picture={of('page.png')} at="size" apply={vi.fn()} onClose={vi.fn()} />);
    expect(screen.queryByText(/narrower than the text/)).not.toBeNull();
  });
});
