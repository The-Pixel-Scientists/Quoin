// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { Headings, headingAt, headings } from './Outline.tsx';
import type { Listed } from './Outline.tsx';

const list: Listed[] = [
  { level: 1, text: 'One', number: '1', block: 0, nth: 0, start: 0, file: 'main.typ' },
  { level: 2, text: 'In one', number: '1.1', block: 4, nth: 1, start: 20, file: 'main.typ' },
  { level: 1, text: 'Two', number: '2', block: 8, nth: 2, start: 40, file: 'main.typ' },
  { level: 1, text: 'Elsewhere', number: '3', block: 0, nth: 0, start: 0, file: 'more.typ' },
];

/** Each row is 20 pixels high. */
function setup(current = 0, shown = list, moves = true) {
  const onChoose = vi.fn();
  const onMove = vi.fn(async () => moves);
  const { rerender } = render(<Headings list={shown} file="main.typ" current={current} onChoose={onChoose} onMove={onMove} />);
  const rows = screen.getAllByRole('button').filter((b) => b.hasAttribute('data-heading'));
  rows.forEach((r, n) => (r.getBoundingClientRect = () => new DOMRect(0, n * 20, 100, 20)));
  rows.forEach((r) => (r.setPointerCapture = () => {}));
  const drag = (from: number, y: number) => {
    fireEvent.pointerDown(rows[from]!, { button: 0, clientY: from * 20 + 10 });
    fireEvent.pointerMove(rows[from]!, { clientY: y });
    fireEvent.pointerUp(rows[from]!, { clientY: y });
    fireEvent.click(rows[from]!);
  };
  const at = (n: number) => rerender(<Headings list={shown} file="main.typ" current={n} onChoose={onChoose} onMove={onMove} />);
  return { rows, onChoose, onMove, drag, at };
}

describe('the outline', () => {
  it('reads the headings of Typst source', () => {
    expect(headings('= Café\n```\n= Not one\n```\n== Two <two>\n').map((h) => [h.level, h.text, h.start])).toEqual([
      [1, 'Café', 0],
      [2, 'Two', 26],
    ]);
  });

  it('knows the heading the cursor is under', () => {
    expect(headingAt(list, 'main.typ', 6)).toBe(1);
    expect(headingAt(list, 'more.typ', 6)).toBe(3);
    expect(headingAt(list, 'main.typ', null)).toBe(-1);
  });

  it('lists each with its number, marks where the cursor is, and goes to the one chosen', () => {
    const { rows, onChoose } = setup(1);
    expect(rows.map((r) => r.textContent)).toEqual(['1One', '1.1In one', '2Two', '3Elsewhere']);
    expect(rows.map((r) => r.getAttribute('aria-current'))).toEqual([null, 'location', null, null]);
    fireEvent.click(rows[2]!);
    expect(onChoose).toHaveBeenCalledWith(list[2]);
  });

  it('is one stop for Tab, with the arrow keys from there', () => {
    const { rows } = setup(1);
    expect(rows.map((r) => r.tabIndex)).toEqual([-1, 0, -1, -1]);
    rows[1]!.focus();
    fireEvent.keyDown(rows[1]!, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(rows[2]);
    fireEvent.keyDown(rows[2]!, { key: 'Home' });
    expect(document.activeElement).toBe(rows[0]);
  });

  it('moves a section with Alt and an arrow key, or its buttons, but not one of another file', () => {
    const { rows, onMove } = setup();
    fireEvent.keyDown(rows[0]!, { key: 'ArrowDown', altKey: true });
    expect(onMove).toHaveBeenLastCalledWith(list[0], 'down');
    fireEvent.click(screen.getByRole('button', { name: 'Move Two up' }));
    expect(onMove).toHaveBeenLastCalledWith(list[2], 'up');
    onMove.mockClear();
    fireEvent.keyDown(rows[3]!, { key: 'ArrowUp', altKey: true });
    expect(onMove).not.toHaveBeenCalled();
    expect(screen.queryByRole('button', { name: 'Move Elsewhere up' })).toBeNull();
  });

  it('takes the keyboard along with a section that moved, and not after one that stayed', async () => {
    for (const moves of [true, false]) {
      const { rows, at } = setup(0, list, moves);
      rows[0]!.focus();
      await act(async () => fireEvent.keyDown(rows[0]!, { key: 'ArrowDown', altKey: true }));
      // Then on to another heading, by the move or by a click in the writing.
      if (!moves) rows[0]!.blur();
      at(2);
      expect(document.activeElement).toBe(moves ? rows[2] : document.body);
      cleanup();
    }
  });

  it('keeps a chapter in a file of its own with the section it is put in', () => {
    const [one, , two, chapter] = list as [Listed, Listed, Listed, Listed];
    const three = { ...two, text: 'Three', number: '4', block: 12, nth: 3, start: 60 };
    const { onMove, drag } = setup(0, [one, two, chapter, three]);
    // Between a section and the chapter in it, and past that, where it is now.
    drag(0, 42);
    drag(1, 55);
    expect(onMove).not.toHaveBeenCalled();
    drag(0, 62);
    expect(onMove).toHaveBeenLastCalledWith(one, { before: 12 });
  });

  it('moves a section that is dragged to where it is let go, and takes that for no click', () => {
    const { onMove, onChoose, drag } = setup();
    drag(2, 22);
    expect(onMove).toHaveBeenLastCalledWith(list[2], { before: 4 });
    drag(0, 55);
    expect(onMove).toHaveBeenLastCalledWith(list[0], 'end');
    onMove.mockClear();
    // Into itself, before the next one, and into another file.
    drag(0, 35);
    drag(0, 42);
    drag(1, 78);
    expect(onMove).not.toHaveBeenCalled();
    expect(onChoose).not.toHaveBeenCalled();
    // A hand that shakes is not dragging.
    drag(1, 32);
    expect(onChoose).toHaveBeenCalledWith(list[1]);
  });
});
