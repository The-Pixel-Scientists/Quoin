// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { expect, it, vi } from 'vitest';

import { ImportNotes } from './ImportNotes.tsx';

it('lists what an import could not bring across, and closes', async () => {
  const user = userEvent.setup();
  const onClose = vi.fn();
  render(<ImportNotes imported={{ from: 'report.md', notes: ['The picture a.png was not found.', 'Some HTML was read as plain text.'] }} onClose={onClose} />);
  expect(screen.getByRole('dialog', { name: 'Imported, with some things to check' }).textContent).toContain('report.md');
  expect(screen.getAllByRole('listitem').map((i) => i.textContent)).toEqual(['The picture a.png was not found.', 'Some HTML was read as plain text.']);
  const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
  expect(result.violations.map((v) => v.id)).toEqual([]);
  await user.click(screen.getByRole('button', { name: 'Show the document' }));
  expect(onClose).toHaveBeenCalled();
});

it('shows nothing when there is nothing to say', () => {
  render(<ImportNotes imported={null} onClose={() => {}} />);
  expect(screen.queryByRole('dialog')).toBeNull();
});
