// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { CloseAsk } from './CloseAsk.tsx';

describe('closing with unsaved writing', () => {
  it('asks nothing until a close is held', () => {
    render(<CloseAsk quitting={null} files={['main.typ']} onSave={async () => true} onAnswer={() => {}} />);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('saves and then lets the window go', async () => {
    const user = userEvent.setup();
    const onSave = vi.fn(async () => true);
    const onAnswer = vi.fn();
    render(<CloseAsk quitting files={['main.typ']} onSave={onSave} onAnswer={onAnswer} />);
    expect(screen.getByRole('dialog').textContent).toContain('Save the changes to main.typ?');
    expect(screen.getByRole('dialog').textContent).toContain('Quoin is about to quit');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(onSave).toHaveBeenCalled();
    expect(onAnswer).toHaveBeenCalledWith(true);
  });

  it('keeps the window when saving fails or the person cancels', async () => {
    const user = userEvent.setup();
    const onAnswer = vi.fn();
    render(<CloseAsk quitting={false} files={['a.typ', 'b.typ']} onSave={async () => false} onAnswer={onAnswer} />);
    expect(screen.getByRole('dialog').textContent).toContain('2 files');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(onAnswer).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onAnswer).toHaveBeenCalledWith(false);
  });

  it('lets the window go without saving', async () => {
    const user = userEvent.setup();
    const onAnswer = vi.fn();
    render(<CloseAsk quitting={false} files={['main.typ']} onSave={async () => true} onAnswer={onAnswer} />);
    await user.click(screen.getByRole('button', { name: 'Don’t save' }));
    expect(onAnswer).toHaveBeenCalledWith(true);
  });
});
