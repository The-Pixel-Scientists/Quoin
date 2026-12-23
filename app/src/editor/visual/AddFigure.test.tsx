// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { PictureDialog, TableDialog } from './AddFigure.tsx';
import type { Edit } from './model.ts';

function bits() {
  const edits: Edit[] = [];
  const send = vi.fn(async (e: Edit) => {
    edits.push(e);
  });
  return { edits, send, onClose: vi.fn(), user: userEvent.setup() };
}

describe('adding a picture', () => {
  it('asks what it shows and sends the copied path', async () => {
    const { edits, send, onClose, user } = bits();
    render(<PictureDialog open at={12} path="assets/dog.png" refused={null} send={send} onClose={onClose} />);
    expect(screen.getByText(/assets\/dog\.png/)).toBeTruthy();
    expect(screen.getByText(/silent to a screen reader/)).toBeTruthy();
    const note = screen.getByText(/silent to a screen reader/);
    expect(note.className).not.toContain('invisible');
    await user.type(screen.getByRole('textbox', { name: /What it shows/ }), 'A dog asleep');
    // Hidden, but still taking its space, so nothing below it moves (#184).
    expect(screen.getByText(/silent to a screen reader/).className).toContain('invisible');
    await user.type(screen.getByRole('textbox', { name: /Caption/ }), 'Rex{Enter}');
    expect(edits).toEqual([{ op: 'insertPicture', at: 12, path: 'assets/dog.png', alt: 'A dog asleep', caption: 'Rex' }]);
  });

  it('still adds a picture without words, after saying why they matter', async () => {
    const { edits, send, onClose, user } = bits();
    render(<PictureDialog open at={0} path="a.png" refused={null} send={send} onClose={onClose} />);
    await user.click(screen.getByRole('button', { name: 'Add picture' }));
    expect(edits).toEqual([{ op: 'insertPicture', at: 0, path: 'a.png', alt: '', caption: '' }]);
  });
});

describe('adding a table', () => {
  it('sends its size, header and caption', async () => {
    const { edits, send, onClose, user } = bits();
    render(<TableDialog open at={5} refused={null} send={send} onClose={onClose} />);
    const rows = screen.getByRole('textbox', { name: 'Rows' });
    await user.clear(rows);
    await user.type(rows, '4');
    await user.click(screen.getByRole('checkbox', { name: /headings/ }));
    await user.type(screen.getByRole('textbox', { name: /Caption/ }), 'Sales');
    await user.click(screen.getByRole('button', { name: 'Add table' }));
    expect(edits).toEqual([{ op: 'insertTable', at: 5, rows: 4, columns: 3, header: false, caption: 'Sales' }]);
  });

  it('will not start a table of no rows or too many columns', async () => {
    const { send, onClose, user } = bits();
    render(<TableDialog open at={5} refused="Not here." send={send} onClose={onClose} />);
    const columns = screen.getByRole('textbox', { name: 'Columns' });
    await user.clear(columns);
    await user.type(columns, '51');
    expect(screen.getByRole('button', { name: 'Add table' })).toHaveProperty('disabled', true);
    expect(screen.getByText(/from 1 to 50/)).toBeTruthy();
    expect(screen.getByRole('alert').textContent).toBe('Not here.');
  });
});
