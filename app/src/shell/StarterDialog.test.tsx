// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { describe, expect, it, vi } from 'vitest';

import type { Starter } from '../app/backend.ts';
import { SaveTemplateDialog, StarterDialog, starterFor } from './StarterDialog.tsx';

const STARTERS: Starter[] = [
  { id: 'plain', name: 'Plain', description: 'A title and a blank page.', own: false },
  { id: 'report', name: 'Report', description: 'Summary and findings.', own: false },
  { id: 'own-thesis', name: 'Thesis', description: 'Chapters', own: true },
];

describe('starting a document from a template (issue #42)', () => {
  it('uses the preset’s starter, then the usual one, then plain', () => {
    expect(starterFor(STARTERS, 'report', 'own-thesis')).toBe('report');
    expect(starterFor(STARTERS, undefined, 'own-thesis')).toBe('own-thesis');
    expect(starterFor(STARTERS, 'own-gone', 'own-also-gone')).toBe('plain');
    // Before the shell has answered, trust the ids.
    expect(starterFor([], undefined, 'own-thesis')).toBe('own-thesis');
  });

  it('lists starters and own templates, and chooses one', async () => {
    const user = userEvent.setup();
    const onChoose = vi.fn();
    const onRemove = vi.fn();
    render(<StarterDialog open starters={STARTERS} initial="report" onClose={() => {}} onChoose={onChoose} onRemove={onRemove} />);
    expect(screen.getByRole('radio', { name: /^Report/ })).toHaveProperty('checked', true);
    expect(screen.getByRole('group', { name: 'Your templates' }).textContent).toContain('Thesis');
    expect(screen.queryByRole('button', { name: 'Remove the template Report' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Remove the template Thesis' }));
    expect(onRemove).toHaveBeenCalledWith(STARTERS[2]);
    await user.click(screen.getByRole('radio', { name: /^Thesis/ }));
    await user.click(screen.getByRole('button', { name: 'Choose where to make it' }));
    expect(onChoose).toHaveBeenCalledWith('own-thesis');
  });

  it('shows each one’s first page, and draws shipped ones once', async () => {
    const picture = vi.fn((id: string) => (id === 'report' ? Promise.reject(new Error('no')) : Promise.resolve(`<svg id="${id}"/>`)));
    const props = { starters: STARTERS, picture, initial: 'plain', onClose: () => {}, onChoose: () => {} };
    const { rerender } = render(<StarterDialog open {...props} />);
    await waitFor(() => expect(document.querySelectorAll('img')).toHaveLength(2));
    // Decoration: the name and description say what it is.
    expect([...document.querySelectorAll('img')].map((i) => [i.alt, decodeURIComponent(i.src)])[0]).toEqual(['', 'data:image/svg+xml,<svg id="plain"/>']);
    const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => v.id)).toEqual([]);
    rerender(<StarterDialog open={false} {...props} />);
    picture.mockClear();
    rerender(<StarterDialog open {...props} />);
    // The person's own may have been replaced since, and Report gets another try.
    await waitFor(() => expect(picture.mock.calls.map(([id]) => id)).toEqual(['report', 'own-thesis']));
  });

  it('makes one from a Word file, picks it and says what to check (issue #312)', async () => {
    const user = userEvent.setup();
    const made: Starter = { id: 'own-house', name: 'House', description: 'Made from House.dotx.', own: true };
    const answers = [Promise.resolve(null), Promise.reject(new Error('That is not a Word document.')), Promise.resolve({ id: made.id, name: made.name, notes: ['Gotham is not on this computer.'] })];
    answers[1]!.catch(() => {});
    const onChoose = vi.fn();
    const props = { onClose: () => {}, onChoose, initial: 'plain', onFromWord: vi.fn(() => answers.shift()!) };
    const { rerender } = render(<StarterDialog open starters={STARTERS} {...props} />);
    const button = () => screen.findByRole('button', { name: 'Make one from a Word file…' });
    await user.click(await button());
    expect((await button()) && screen.queryByRole('alert')).toBeNull();
    await user.click(await button());
    expect((await screen.findByRole('alert')).textContent).toBe('That is not a Word document.');
    await user.click(await button());
    expect(await screen.findByText('House is with your templates.')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByText('Gotham is not on this computer.')).toBeTruthy();
    // The list is read again, and the new one is picked in it.
    rerender(<StarterDialog open starters={[...STARTERS, made]} {...props} />);
    expect(screen.getByRole('radio', { name: /^House/ })).toHaveProperty('checked', true);
    const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => v.id)).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'Choose where to make it' }));
    expect(onChoose).toHaveBeenCalledWith('own-house');
  });

  it('changes the template of the open document, and says why it cannot (issue #368)', async () => {
    const user = userEvent.setup();
    const answers = [Promise.reject(new Error('This document uses “aside”, which only its template now has.')), Promise.resolve()];
    answers[0]!.catch(() => {});
    const onChange = vi.fn(() => answers.shift()!);
    render(<StarterDialog open starters={STARTERS.slice(1)} initial="report" onClose={() => {}} onChoose={() => {}} onChange={onChange} />);
    expect(screen.getByRole('dialog', { name: 'Change the template' }).textContent).toContain('You can put it back afterwards.');
    await user.click(screen.getByRole('button', { name: 'Use this template' }));
    expect((await screen.findByRole('alert')).textContent).toContain('uses “aside”');
    await user.click(screen.getByRole('radio', { name: /^Thesis/ }));
    await user.click(screen.getByRole('button', { name: 'Use this template' }));
    expect(onChange.mock.calls).toEqual([['report'], ['own-thesis']]);
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => v.id)).toEqual([]);
  });

  it('says how to make a template when there are none', () => {
    render(<StarterDialog open starters={STARTERS.slice(0, 2)} initial="plain" onClose={() => {}} onChoose={() => {}} />);
    expect(screen.getByRole('group', { name: 'Your templates' }).textContent).toContain('Save as template');
  });

  it('saves a template, and offers to replace one of the same name', async () => {
    const user = userEvent.setup();
    const onSave = vi.fn().mockResolvedValue(undefined);
    render(<SaveTemplateDialog open starters={STARTERS} onClose={() => {}} onSave={onSave} />);
    await user.click(screen.getByRole('button', { name: 'Save template' }));
    expect(screen.getByRole('alert').textContent).toContain('Give the template a name.');
    await user.type(screen.getByRole('textbox', { name: 'Name' }), 'thesis');
    expect(screen.getByText(/already have a template called Thesis/)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Replace template' }));
    expect(onSave).toHaveBeenCalledWith('thesis', '', true, false);
  });

  it('leaves the writing out of a template with slots, unless asked to keep it', async () => {
    const user = userEvent.setup();
    const onSave = vi.fn().mockResolvedValue(undefined);
    render(<SaveTemplateDialog open slots starters={STARTERS} onClose={() => {}} onSave={onSave} />);
    await user.type(screen.getByRole('textbox', { name: 'Name' }), 'House{Enter}');
    expect(onSave).toHaveBeenLastCalledWith('House', '', false, true);
    await waitFor(() => expect(screen.getByRole('button', { name: 'Save template' }).hasAttribute('disabled')).toBe(false));
    await user.click(screen.getByRole('checkbox', { name: /Leave the writing/ }));
    await user.click(screen.getByRole('button', { name: 'Save template' }));
    expect(onSave).toHaveBeenLastCalledWith('House', '', false, false);
  });

  it('shows why the shell refused', async () => {
    const user = userEvent.setup();
    render(<SaveTemplateDialog open starters={STARTERS} onClose={() => {}} onSave={() => Promise.reject(new Error('The disk is full.'))} />);
    await user.type(screen.getByRole('textbox', { name: 'Name' }), 'Letters{Enter}');
    expect((await screen.findByRole('alert')).textContent).toContain('The disk is full.');
  });

  it('has no axe violations', async () => {
    render(<StarterDialog open starters={STARTERS} initial="plain" onClose={() => {}} onChoose={() => {}} onRemove={() => {}} />);
    const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => v.id)).toEqual([]);
  });
});
