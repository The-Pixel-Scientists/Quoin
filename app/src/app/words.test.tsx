// SPDX-License-Identifier: AGPL-3.0-or-later
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';

import { WordsDialog } from './WordsDialog.tsx';
import { keepLimit, limitOf, sayWords } from './words.ts';

const apart = { headings: 40, notes: 50, tables: 10 };
const here = { words: 850, apart };
const rest = { files: 1, words: 1000, apart: { headings: 0, notes: 100, tables: 0 } };

it('counts against a limit, with or without what is no part of the text (#490)', () => {
  const most = { most: 1000, alone: false };
  expect(sayWords(here, null, true, 0)).toBe('850 words');
  expect(sayWords(here, null, true, 0, most)).toBe('850 of 1,000 words');
  expect(sayWords(here, null, true, 12, most)).toBe('12 words selected, 850 of 1,000 words');
  expect(sayWords(here, null, true, 0, { most: 800, alone: false })).toBe('850 words, 50 over the limit');
  expect(sayWords(here, null, true, 0, { most: 800, alone: true })).toBe('750 of 800 words');
  expect(sayWords(here, rest, false, 0, { most: 1650, alone: true })).toBe('850 words here, 1,650 of 1,650 words');
  expect(sayWords(here, rest, false, 0)).toBe('850 words, 1,850 in the whole document');
});

it('says what the words are in, and takes a limit', async () => {
  const user = userEvent.setup();
  const keep = vi.fn();
  render(<WordsDialog open length={here} limit={null} keep={keep} onClose={() => {}} />);
  expect(screen.getAllByRole('row').map((r) => r.textContent)).toEqual(['In the text itself750', 'In the title and headings40', 'In footnotes50', 'In tables and captions10', 'In all850']);
  const limit = screen.getByRole('textbox', { name: 'Word limit' });
  await user.type(limit, 'lots{Enter}');
  expect(screen.getByRole('alert').textContent).toContain('Write the limit as a number');
  expect(keep).not.toHaveBeenCalled();
  await user.clear(limit);
  await user.type(limit, '2,000');
  await user.click(screen.getByRole('checkbox', { name: /^Count only the text itself/ }));
  await user.click(screen.getByRole('button', { name: 'Save' }));
  expect(keep).toHaveBeenCalledWith({ most: 2000, alone: true });
});

it('says how easy the writing is to read, where it can (#511)', () => {
  const longest = { words: 34, text: 'We went over the hill and down to the sea again.' };
  const shown = (words: number) => <WordsDialog open length={here} limit={null} ease={{ score: 64, each: 17, longest: { ...longest, words } }} keep={() => {}} onClose={() => {}} />;
  const { rerender } = render(shown(34));
  expect(screen.getByText('Reading ease:').parentElement!.textContent).toBe('Reading ease: 64 of 100, plain English');
  expect(screen.getByText(/^Sentences have/).textContent).toBe('Sentences have about 17 words. The longest has 34: “We went over the hill and down to…”');
  rerender(shown(25));
  expect(screen.getByText(/^Sentences have/).textContent).toBe('Sentences have about 17 words. ');
  rerender(<WordsDialog open length={here} limit={null} ease={null} keep={() => {}} onClose={() => {}} />);
  expect(screen.queryByText('Reading ease:')).toBeNull();
});

it('keeps the limit of each document', () => {
  localStorage.removeItem('quoin.wordLimits');
  keepLimit('/a/main.typ', { most: 500, alone: true });
  keepLimit('/b/main.typ', { most: 900, alone: false });
  expect([limitOf('/a/main.typ')?.most, limitOf('/b/main.typ')?.most, limitOf('/c/main.typ')]).toEqual([500, 900, null]);
  keepLimit('/a/main.typ', null);
  expect(limitOf('/a/main.typ')).toBeNull();
  localStorage.setItem('quoin.wordLimits', '{"odd":');
  expect(limitOf('/b/main.typ')).toBeNull();
});
