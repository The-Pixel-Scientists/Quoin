// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Visual maths (issue #20): the dialog with the drawn field, and opening an
// equation from the visual editor.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { MathDialog } from './MathDialog.tsx';
import type { EditorView } from './model.ts';
import sample from './sample-view.json';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';

const view = sample as unknown as EditorView;
const at = (piece: string) => new TextEncoder().encode(view.source.slice(0, view.source.indexOf(piece))).length;

/** A stand-in for MathLive's element: holds a value and nothing else. */
class FakeField extends HTMLElement {
  value = '';
}
const load = async () => {
  if (!customElements.get('math-field')) customElements.define('math-field', FakeField);
};
const drawn = () => screen.findByLabelText('Equation, drawn') as Promise<FakeField>;

describe('the maths dialog', () => {
  it('shows an equation in both boxes and saves the Typst whole', async () => {
    const apply = vi.fn(async () => null);
    const onClose = vi.fn();
    render(<MathDialog target={{ range: { start: 67, end: 72 }, source: '$x^2$' }} apply={apply} onClose={onClose} load={load} />);
    const field = await drawn();
    const typst = screen.getByRole('textbox', { name: 'Typst' }) as HTMLTextAreaElement;
    expect(typst.value).toBe('x^2');
    await waitFor(() => expect(field.value).toBe('x^2'));
    expect((screen.getByRole('checkbox', { name: 'On its own line' }) as HTMLInputElement).checked).toBe(false);

    const result = await axe.run(screen.getByRole('dialog'));
    expect(result.violations.map((v) => v.id)).toEqual([]);

    // Typing in the drawn field writes Typst.
    field.value = '\\frac{a}{b}';
    fireEvent(field, new Event('input'));
    await waitFor(() => expect(typst.value).toBe('frac(a, b)'));

    const user = userEvent.setup();
    await user.click(screen.getByRole('checkbox', { name: 'On its own line' }));
    await user.click(screen.getByRole('button', { name: 'Save equation' }));
    expect(apply).toHaveBeenCalledWith({ op: 'replaceMath', from: 67, to: 72, math: '$ frac(a, b) $', alt: '' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('adds a new equation where asked, and says when Typst cannot read it', async () => {
    const apply = vi.fn(async () => 'That would not fit with what is around it, so nothing changed.');
    const onClose = vi.fn();
    render(<MathDialog target={{ at: 12 }} apply={apply} onClose={onClose} load={load} />);
    await drawn();
    const user = userEvent.setup();
    const add = screen.getByRole('button', { name: 'Add equation' });
    expect((add as HTMLButtonElement).disabled).toBe(true);
    await user.type(screen.getByRole('textbox', { name: 'Typst' }), 'sqrt(');
    await user.click(add);
    expect(apply).toHaveBeenCalledWith({ op: 'insertMath', at: 12, math: '$sqrt($', alt: '' });
    expect((await screen.findByRole('alert')).textContent).toBe('Typst cannot read that maths. Check the Typst box.');
    expect(onClose).not.toHaveBeenCalled();
  });

  it('starts in the drawn field in Basic, with the Typst a click away (#299)', async () => {
    const props = { apply: vi.fn(async () => null), onClose: () => {}, load, expert: false };
    const { rerender } = render(<MathDialog {...props} target={{ at: 12 }} />);
    const field = await drawn();
    expect(screen.queryByRole('textbox', { name: 'Typst' })).toBeNull();
    expect((await axe.run(screen.getByRole('dialog'))).violations.map((v) => v.id)).toEqual([]);
    field.value = 'x^2';
    fireEvent(field, new Event('input'));
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Show the Typst' }));
    const typst = screen.getByRole('textbox', { name: 'Typst' }) as HTMLTextAreaElement;
    expect([typst.value, document.activeElement]).toEqual(['x^2', typst]);
    await user.click(screen.getByRole('button', { name: 'Add equation' }));
    expect(props.apply).toHaveBeenCalledWith({ op: 'insertMath', at: 12, math: '$x^2$', alt: '' });
    // One the field cannot draw is there to be read.
    rerender(<MathDialog {...props} target={{ range: { start: 1, end: 9 }, source: '$#calc.pi$' }} />);
    expect(await screen.findByRole('textbox', { name: 'Typst' })).toBeTruthy();
  });

  it('takes Enter for the button, but not where it makes a row, and starts on a line of its own on an empty one', async () => {
    const props = { apply: vi.fn(async () => null), onClose: vi.fn(), load, expert: false };
    render(<MathDialog {...props} target={{ at: 12, alone: true }} />);
    const field = await drawn();
    const enter = (then: string) => {
      fireEvent.keyDown(field, { key: 'Enter' });
      fireEvent(field, new Event('change'));
      field.value = then;
      fireEvent(field, new Event('input'));
    };
    const settled = () => act(() => new Promise((done) => setTimeout(done, 5)));
    field.value = 'x';
    fireEvent(field, new Event('input'));
    // Left with the mouse, it says the same as with Enter.
    fireEvent(field, new Event('change'));
    enter('x+1');
    await settled();
    expect(props.apply).not.toHaveBeenCalled();
    enter('x+1');
    await waitFor(() => expect(props.onClose).toHaveBeenCalledTimes(1));
    expect(props.apply).toHaveBeenCalledWith({ op: 'insertMath', at: 12, math: '$ x + 1 $', alt: '' });
  });

  it('never saves what is not drawn, and leaves the Typst where it is being written', async () => {
    const props = { apply: vi.fn(async () => null), onClose: () => {}, load, expert: false };
    const { rerender } = render(<MathDialog {...props} target={{ at: 12 }} />);
    const field = await drawn();
    const write = (tex: string) => {
      field.value = tex;
      fireEvent(field, new Event('input'));
    };
    const add = () => screen.getByRole<HTMLButtonElement>('button', { name: 'Add equation' });
    write('x^2');
    await waitFor(() => expect(add().disabled).toBe(false));
    // Half of a fraction, with the other box still empty.
    write('x^2+\\frac{1}{\\placeholder{}}');
    expect(await screen.findByText(/^Part of this is not finished/)).toBeTruthy();
    expect(add().disabled).toBe(true);
    write('x^2+\\frac{1}{3}');
    await waitFor(() => expect(add().disabled).toBe(false));
    expect(screen.queryByText(/^Part of this is not finished/)).toBeNull();

    // A box shown because of what is in it does not go when that does.
    rerender(<MathDialog {...props} target={{ range: { start: 1, end: 9 }, source: '$#calc.pi$' }} />);
    const typst = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Typst' });
    await userEvent.setup().type(typst, '{Control>}a{/Control}pi r^2');
    expect(typst.isConnected).toBe(true);
    expect(typst.value).toBe('pi r^2');
  });

  it('keeps the Typst box working when the drawn field cannot load', async () => {
    render(<MathDialog target={{ at: 0 }} apply={async () => null} onClose={() => {}} load={() => Promise.reject(new Error('offline'))} />);
    expect(await screen.findByText('The drawn editor could not load. The Typst box still works.')).toBeTruthy();
    expect(screen.getByRole('textbox', { name: 'Typst' })).toBeTruthy();
  });
});

describe('equations in the visual editor', () => {
  // jsdom has no layout, so a click cannot be placed; the click handler shares openMath with Enter.
  it('opens an equation with Enter once selected', () => {
    const onMath = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="main.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onMath={onMath} />);
    const box = screen.getByRole('textbox', { name: 'Visual editor for main.typ' });
    const want = { range: { start: at('$x^2$'), end: at('$x^2$') + 5 }, source: '$x^2$', alt: '' };

    act(() => ref.current!.reveal(at('$x^2$')));
    fireEvent.keyDown(box, { key: 'ArrowRight', keyCode: 39 });
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onMath).toHaveBeenLastCalledWith(want);

  });

  it('asks for a new equation with Ctrl+Alt+M', () => {
    const onAsk = vi.fn();
    render(<VisualEditor file="m.typ" view={view} send={async () => view} onView={() => {}} onRefused={() => {}} onAsk={onAsk} />);
    fireEvent.keyDown(screen.getByRole('textbox', { name: 'Visual editor for m.typ' }), { key: 'm', code: 'KeyM', ctrlKey: true, altKey: true });
    expect(onAsk).toHaveBeenCalledWith('math');
  });
});
