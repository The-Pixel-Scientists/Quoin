// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Making real headings and lists of those made by hand (issue #528).
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { expect, it, vi } from 'vitest';

import { ImportNotes } from '../shell/ImportNotes.tsx';
import { TidyDialog } from './TidyDialog.tsx';
import type { ByHand } from './backend.ts';

const one = (n: number, what: ByHand['what'], words: string, count = 1, level: number | null = null): ByHand => ({ n, what, level, words, count });
const found = [one(0, 'title', 'Harbour'), one(1, 'numbers', '', 2), one(2, 'heading', '1. Boats', 1, 1), one(3, 'heading', '2. Nets', 1, 2), one(4, 'bullets', 'rope', 3), one(5, 'caption', 'Budget')];

it('lists what was made by hand, and makes real what stays ticked', async () => {
  const user = userEvent.setup();
  const onTidy = vi.fn();
  render(<TidyDialog found={found} refused={null} onTidy={onTidy} onClose={() => {}} />);
  expect(screen.getAllByRole('listitem').map((i) => i.textContent)).toEqual([
    'HarbourTitle',
    'Let Quoin number the headings2 have a number typed in front. Quoin’s stay right when a heading moves.',
    '1. BoatsHeading 1',
    '2. NetsHeading 2',
    'rope and 2 moreBulleted list',
    'BudgetCaption',
  ]);
  const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
  expect(result.violations.map((v) => v.id)).toEqual([]);
  await user.click(screen.getByRole('checkbox', { name: /^Harbour/ }));
  await user.click(screen.getByRole('button', { name: 'Make them real' }));
  expect(onTidy.mock.lastCall![0].map((f: ByHand) => f.n)).toEqual([1, 2, 3, 4, 5]);
  // None, and all again.
  await user.click(screen.getByRole('button', { name: 'Tick none' }));
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Make them real' }).disabled).toBe(true);
  await user.click(screen.getByRole('button', { name: 'Tick all' }));
  expect(screen.getAllByRole<HTMLInputElement>('checkbox').every((c) => c.checked)).toBe(true);
});

it('is offered after an import that left things out', async () => {
  const user = userEvent.setup();
  const [onClose, onTidy] = [vi.fn(), vi.fn()];
  const imported = { from: 'pack.docx', notes: ['A picture was not found.'] };
  const { rerender } = render(<ImportNotes imported={imported} onClose={onClose} onTidy={onTidy} />);
  expect(screen.queryByRole('button', { name: 'Tidy up…' })).toBeNull();
  rerender(<ImportNotes imported={{ ...imported, byHand: true }} onClose={onClose} onTidy={onTidy} />);
  await user.click(screen.getByRole('button', { name: 'Tidy up…' }));
  expect([onClose.mock.calls.length, onTidy.mock.calls.length]).toEqual([1, 1]);
});

it('leaves clauses typed where the headings keep their typed numbers', async () => {
  const user = userEvent.setup();
  const onTidy = vi.fn();
  render(<TidyDialog found={[one(0, 'numbers', '', 2), one(1, 'heading', '1. Boats', 1, 1), one(2, 'clauses', 'Keep them dry', 5), one(3, 'mentions', '1.1(a)', 2)]} refused={null} onTidy={onTidy} onClose={() => {}} />);
  const ticks = () => screen.getAllByRole<HTMLInputElement>('checkbox').map((c) => c.checked);
  await user.click(screen.getByRole('checkbox', { name: /^Let Quoin number/ }));
  expect(ticks()).toEqual([false, true, false, false]);
  await user.click(screen.getByRole('checkbox', { name: /^Keep them dry/ }));
  expect(ticks()).toEqual([true, true, true, false]);
  await user.click(screen.getByRole('checkbox', { name: /such as 1\.1\(a\)/ }));
  expect(ticks()).toEqual([true, true, true, true]);
  await user.click(screen.getByRole('checkbox', { name: /^Keep them dry/ }));
  expect(ticks()).toEqual([true, true, false, false]);
});

it('leaves mentions of a table typed where its caption stays typed (#552)', async () => {
  const onTidy = vi.fn();
  render(<TidyDialog found={[one(0, 'caption', 'Boats by port', 1), one(1, 'figures', 'Table 1', 2)]} refused={null} onTidy={onTidy} onClose={() => {}} />);
  const [caption, figures] = screen.getAllByRole('checkbox') as HTMLInputElement[];
  expect(screen.getByText(/2 places say the number of one, such as Table 1/)).toBeTruthy();
  await userEvent.click(caption!);
  expect(figures!.checked).toBe(false);
  await userEvent.click(caption!);
  await userEvent.click(figures!);
  expect(figures!.checked).toBe(true);
});
