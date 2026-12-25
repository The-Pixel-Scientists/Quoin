// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { describe, expect, it, vi } from 'vitest';

import { colour, LockedDrawer } from './LockedDrawer.tsx';

describe('the locked-block drawer (issue #15)', () => {
  it('colours text from byte ranges, after letters of more than one byte', () => {
    // "é" is two bytes, so `set` starts at byte 4, not 3.
    const text = 'é #set x';
    const pieces = colour(text, [{ range: { start: 3, end: 7 }, class: 'typ-key' }]);
    expect(pieces).toEqual([{ text: 'é ' }, { text: '#set', class: 'typ-key' }, { text: ' x' }]);
    expect(colour('😀a', [{ range: { start: 4, end: 5 }, class: 'typ-func' }])).toEqual([{ text: '😀' }, { text: 'a', class: 'typ-func' }]);
  });

  it('edits the Typst, saves it and closes', async () => {
    const onSave = vi.fn(async () => null);
    const onClose = vi.fn();
    const colourise = vi.fn(async () => [{ range: { start: 1, end: 4 }, class: 'typ-key' }]);
    render(<LockedDrawer source="#set page(margin: 1cm)" colourise={colourise} onSave={onSave} onClose={onClose} />);
    const user = userEvent.setup();
    const dialog = await screen.findByRole('dialog', { name: 'Edit locked Typst' });
    const area = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Typst' });
    expect(document.activeElement).toBe(area);
    await waitFor(() => expect(dialog.querySelector('.typ-key')?.textContent).toBe('set'));
    const save = screen.getByRole('button', { name: 'Save Typst' });
    expect((save as HTMLButtonElement).disabled).toBe(true);
    await user.clear(area);
    await user.type(area, '#set page(margin: 2cm)');
    await user.keyboard('{Control>}{Enter}{/Control}');
    expect(onSave).toHaveBeenCalledWith('#set page(margin: 2cm)');
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it('keeps the drawer open and says why when the change is refused', async () => {
    const onClose = vi.fn();
    render(<LockedDrawer source="#mystery(1)" colourise={async () => []} onSave={async () => 'That would not fit with what is around it, so nothing changed.'} onClose={onClose} />);
    const user = userEvent.setup();
    const area = await screen.findByRole('textbox', { name: 'Typst' });
    await user.type(area, '(');
    await user.click(screen.getByRole('button', { name: 'Save Typst' }));
    expect((await screen.findByRole('alert')).textContent).toBe('That would not fit with what is around it, so nothing changed.');
    expect(onClose).not.toHaveBeenCalled();
  });

  it('offers to write in a heading that is a call (issue #387)', async () => {
    const onHeading = vi.fn(async () => null);
    const onClose = vi.fn();
    render(<LockedDrawer source="#heading(numbering: none)[Works]" colourise={async () => []} onSave={async () => null} onHeading={onHeading} onClose={onClose} />);
    await userEvent.setup().click(await screen.findByRole('button', { name: 'Write in this heading' }));
    expect(onHeading).toHaveBeenCalledOnce();
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it('has no axe violations', async () => {
    render(<LockedDrawer source="#set text(size: 11pt)" colourise={async () => []} onSave={async () => null} onClose={() => {}} />);
    await screen.findByRole('dialog');
    const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations).toEqual([]);
  });
});
