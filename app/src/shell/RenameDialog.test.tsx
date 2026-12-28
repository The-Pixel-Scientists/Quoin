// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { expect, it, vi } from 'vitest';

import { RenameDialog } from './RenameDialog.tsx';

it('asks for a name, and says why it cannot be that one (#465)', async () => {
  const rename = vi.fn(async (name: string) => (name === 'Taken' ? 'There is one.' : null));
  const onClose = vi.fn();
  render(<RenameDialog open name="Report" rename={rename} onClose={onClose} />);
  const box = screen.getByLabelText('Name') as HTMLInputElement;
  expect(box.value).toBe('Report');
  fireEvent.change(box, { target: { value: ' Taken ' } });
  fireEvent.keyDown(box, { key: 'Enter' });
  await waitFor(() => expect(screen.getByRole('alert').textContent).toBe('There is one.'));
  expect(onClose).not.toHaveBeenCalled();
  fireEvent.change(box, { target: { value: 'Final' } });
  expect(screen.getByRole('alert').textContent).toBe('');
  fireEvent.click(screen.getByRole('button', { name: 'Rename' }));
  await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  expect(rename.mock.calls).toEqual([['Taken'], ['Final']]);
});

it('does nothing for the name it has', () => {
  const rename = vi.fn(async () => null);
  const onClose = vi.fn();
  render(<RenameDialog open name="Report" rename={rename} onClose={onClose} />);
  fireEvent.click(screen.getByRole('button', { name: 'Rename' }));
  expect(onClose).toHaveBeenCalledOnce();
  expect(rename).not.toHaveBeenCalled();
});
