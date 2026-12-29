// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What a few letters become as they are typed, in Preferences (issue #510).

import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, expect, it } from 'vitest';

import { sampleBackend } from '../app/backend.ts';
import { cleanSwaps, readPrefs } from '../app/prefs.ts';
import { StoreProvider } from '../app/store.tsx';
import { PreferencesDialog } from './Preferences.tsx';

beforeEach(() => localStorage.clear());

it('keeps a list of them, and opens at it when asked to', async () => {
  render(
    <StoreProvider backend={sampleBackend()}>
      <PreferencesDialog open at="swaps" onOpenChange={() => {}} />
    </StoreProvider>,
  );
  const user = userEvent.setup();
  const here = within(screen.getByRole('region', { name: 'Replace as you type' }));
  const [typed, becomes] = here.getAllByRole<HTMLInputElement>('textbox') as [HTMLInputElement, HTMLInputElement];
  expect(document.activeElement).toBe(typed);
  await user.type(typed, 'teh{Tab}the{Enter}');
  // It goes on with the next.
  expect(document.activeElement).toBe(typed);
  await user.type(typed, 'a b');
  expect(here.getByText(/has to be one word/)).toBeTruthy();
  expect(here.getByRole('button', { name: 'Add' }).getAttribute('aria-disabled')).toBe('true');
  await user.clear(typed);
  await user.type(typed, 'teh');
  await user.type(becomes, 'The');
  await user.click(here.getByRole('button', { name: 'Change' }));
  expect(readPrefs().swaps).toEqual([{ typed: 'teh', becomes: 'The' }]);
  const { violations } = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
  expect(violations).toEqual([]);
  await user.click(here.getByRole('button', { name: 'Remove teh' }));
  expect(readPrefs().swaps).toEqual([]);
});

it('leaves out what can never work', () => {
  const swaps = [{ typed: ' wrt ', becomes: 'with\nregard to' }, { typed: 'wrt', becomes: 'x' }, { typed: 'a b', becomes: 'c' }, { typed: 'a', becomes: 'a' }, { typed: 'b' }, null, 3];
  expect(cleanSwaps(swaps)).toEqual([{ typed: 'wrt', becomes: 'with regard to' }]);
  expect(cleanSwaps('no list')).toEqual([]);
  localStorage.setItem('quoin.swaps', '{');
  expect(readPrefs().swaps).toEqual([]);
});
