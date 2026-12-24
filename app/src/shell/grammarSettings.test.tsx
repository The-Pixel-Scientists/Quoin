// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Who checks the grammar, in Preferences (issue #288).

import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, expect, it, vi } from 'vitest';

import { sampleBackend } from '../app/backend.ts';
import type { Backend } from '../app/backend.ts';
import { StoreProvider } from '../app/store.tsx';
import { PreferencesDialog } from './Preferences.tsx';

beforeEach(() => localStorage.clear());

function open(find: (address: string) => Promise<void>) {
  const backend: Backend = { ...sampleBackend(), grammar: { check: async () => [], ignore: async () => {}, find } };
  render(
    <StoreProvider backend={backend}>
      <PreferencesDialog open onOpenChange={() => {}} />
    </StoreProvider>,
  );
  return within(screen.getByRole('region', { name: 'Grammar' }));
}

it('is off until it is chosen, and says whether LanguageTool answers', async () => {
  const find = vi.fn(async (): Promise<void> => Promise.reject('LanguageTool did not answer.'));
  const here = open(find);
  const user = userEvent.setup();
  expect((here.getByRole('radio', { name: 'Off' }) as HTMLInputElement).checked).toBe(true);
  expect(here.queryByRole('textbox')).toBeNull();

  await user.click(here.getByRole('radio', { name: 'LanguageTool' }));
  const box = here.getByRole('textbox', { name: 'Address of LanguageTool on this computer' }) as HTMLInputElement;
  expect(box.value).toBe('http://localhost:8081');
  await user.click(here.getByRole('button', { name: 'See if it answers' }));
  expect(await here.findByText('LanguageTool did not answer.')).toBeTruthy();

  await user.clear(box);
  await user.type(box, 'localhost:8082');
  expect(here.getByRole('status').textContent).toBe('');
  find.mockResolvedValueOnce(undefined);
  await user.click(here.getByRole('button', { name: 'See if it answers' }));
  expect(await here.findByText('LanguageTool is there and answers.')).toBeTruthy();
  expect(find).toHaveBeenLastCalledWith('localhost:8082');
  expect([localStorage.getItem('quoin.grammar'), localStorage.getItem('quoin.languagetool')]).toEqual(['languagetool', 'localhost:8082']);
  expect((await axe.run(screen.getByRole('dialog'))).violations.map((v) => v.id)).toEqual([]);
});
