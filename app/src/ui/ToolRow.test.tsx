// @vitest-environment jsdom
// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';

import { ToolRow, folded } from './ToolRow.tsx';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('folds the tools used least first, and only as many as it must', () => {
  const tools = [{ id: 'bold', node: null }, { id: 'table', fold: 1, node: null }, { id: 'data', fold: 3, node: null }, { id: 'link', fold: 2, node: null }];
  const at = (room: number) => folded(tools, () => 50, room, 40);
  // Four of 50 with a gap of 4 between them.
  expect(at(212)).toEqual([]);
  expect(at(211)).toEqual(['data']);
  expect(at(201)).toEqual(['data', 'link']);
  // One that always stays does, whatever the room.
  expect(at(10)).toEqual(['data', 'link', 'table']);
  // Some are under More from the start, which then takes its room too.
  const kept = (room: number) => folded([...tools, { id: 'strike', fold: Infinity, node: null }], (id) => (id === 'strike' ? 0 : 50), room, 40);
  expect(kept(0)).toEqual(['strike']);
  expect(kept(256)).toEqual(['strike']);
  expect(kept(255)).toEqual(['strike', 'data']);
  // A wide one leaves its room to those that went before it.
  expect(folded(tools, (id) => (id === 'link' ? 150 : 50), 211, 40)).toEqual(['link']);
});

it('puts a long list under More in groups, and a short one in none (#299)', async () => {
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
  const names = ['Highlight', 'Centre', 'Contents', 'Chapter', 'Equation', 'Data', 'Move up'];
  const group = (n: string) => (n === 'Highlight' ? 'Words' : n === 'Centre' ? 'Paragraph' : n === 'Move up' ? 'Arrange' : 'Add');
  const tools = names.map((n) => ({ id: n, group: group(n), fold: Infinity, node: <button>{n}</button> }));
  const { rerender } = render(<ToolRow label="Writing tools" tools={tools} />);
  await userEvent.setup().click(screen.getByRole('button', { name: 'More' }));
  const groups = () => within(screen.getByRole('group', { name: 'More tools' })).queryAllByRole('group');
  expect(groups().map((g) => [g.getAttribute('aria-label'), within(g).getAllByRole('button').length])).toEqual([['Words', 1], ['Paragraph', 1], ['Add', 4], ['Arrange', 1]]);
  rerender(<ToolRow label="Writing tools" tools={tools.slice(0, 6)} />);
  expect(groups()).toEqual([]);
});

it('keeps one row as the window narrows, with the rest under More (issue #218)', async () => {
  let room = 400;
  let resized = () => {};
  vi.stubGlobal('ResizeObserver', class { constructor(then: () => void) { resized = then; } observe() {} disconnect() {} });
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => room);
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(100);
  const pressed = vi.fn();
  const names = ['Bold', 'Table', 'Data', 'Link'];
  render(<ToolRow label="Writing tools" tools={names.map((n, i) => ({ id: n, ...(i ? { fold: i } : {}), node: <button onClick={() => pressed(n)}>{n}</button> }))} />);
  const user = userEvent.setup();
  const shown = () => screen.getAllByRole('button').map((b) => b.textContent);
  expect(shown()).toEqual(['Bold', 'Table', 'More']);

  await user.click(screen.getByRole('button', { name: 'More' }));
  const more = within(screen.getByRole('group', { name: 'More tools' }));
  expect(more.getAllByRole('button').map((b) => b.textContent)).toEqual(['Data', 'Link']);
  await user.click(more.getByRole('button', { name: 'Link' }));
  expect(pressed).toHaveBeenCalledWith('Link');
  expect(screen.queryByRole('group')).toBeNull();

  screen.getByRole('button', { name: 'More' }).focus();
  await user.keyboard('{Enter}');
  screen.getByRole('button', { name: 'Data' }).focus();
  await user.keyboard('{Escape}');
  expect(screen.queryByRole('group')).toBeNull();
  expect(document.activeElement?.textContent).toBe('More');

  room = 500;
  act(() => resized());
  expect(shown()).toEqual(names);
});

it('leaves the keyboard where it is when a tool is clicked', async () => {
  vi.stubGlobal('ResizeObserver', class {
    observe() {}
    disconnect() {}
  });
  const pressed = vi.fn();
  render(
    <>
      <textarea aria-label="Writing" />
      <ToolRow label="Table" tools={[{ id: 'a', node: <button onClick={pressed}>Right</button> }, { id: 'b', fold: 1, node: <button onClick={pressed}>Sort</button> }]} />
    </>,
  );
  const writing = screen.getByLabelText('Writing');
  writing.focus();
  const user = userEvent.setup();
  for (const button of screen.getAllByRole('button')) await user.click(button);
  expect(pressed).toHaveBeenCalled();
  expect(document.activeElement).toBe(writing);
  // Escape closes the list and is not typed.
  if (screen.queryByRole('group')) await user.keyboard('{Escape}');
  expect(screen.queryByRole('group')).toBeNull();
  expect(document.activeElement).toBe(writing);
});
