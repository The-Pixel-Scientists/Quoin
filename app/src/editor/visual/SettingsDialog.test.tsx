// SPDX-License-Identifier: AGPL-3.0-or-later
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { Edit, Running } from './model';
import { SettingsDialog } from './SettingsDialog';

describe('Settings of a document made from a template', () => {
  it('has what is not the template’s to set', async () => {
    const user = userEvent.setup();
    const apply = vi.fn<(edit: Edit) => Promise<string | null>>(async () => null);
    render(<SettingsDialog open templated settings={{}} onClose={() => {}} apply={apply} />);
    expect(screen.queryByLabelText('Header')).toBeNull();
    await user.type(screen.getByLabelText('Words across the page'), 'DRAFT');
    await user.click(screen.getByLabelText('Number the lines, for reviewers'));
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(apply.mock.calls.map(([edit]) => edit)).toEqual([expect.objectContaining({ rule: 'par.line', value: '"1"' }), expect.objectContaining({ mark: 'DRAFT' })]);
  });
});

describe('A picture behind the page (issue #471)', () => {
  it('is on every page or the first, and one that is not used after all goes again', async () => {
    const user = userEvent.setup();
    const apply = vi.fn<(edit: Edit) => Promise<string | null>>(async () => null);
    const paths = ['assets/old.png', 'assets/letterhead.png', null];
    const takeBack = vi.fn();
    const show = (running?: Running) => <SettingsDialog open templated settings={{}} {...(running ? { running } : {})} pickPicture={async () => paths.shift() ?? null} takeBack={takeBack} onClose={() => {}} apply={apply} />;
    const { unmount } = render(show());
    await user.click(screen.getByRole('button', { name: /^Picture behind the page Choose/ }));
    await screen.findByText('old.png');
    await user.click(screen.getByRole('button', { name: /^Picture behind the page Choose/ }));
    await screen.findByText('letterhead.png');
    // Thinking better of it in the system's own dialog changes nothing.
    await user.click(screen.getByRole('button', { name: /^Picture behind the page Choose/ }));
    await user.click(screen.getByLabelText('Only on the first page'));
    await user.click(screen.getByRole('button', { name: 'Save' }));
    const behind = { path: 'assets/letterhead.png', first: true };
    expect(apply.mock.calls.map(([edit]) => edit)).toEqual([expect.objectContaining({ op: 'setRunning', behind })]);
    expect(takeBack.mock.calls).toEqual([['assets/old.png']]);
    unmount();

    render(show({ top: false, side: 'center', header: 'Quay', footer: '', headerByHand: false, footerByHand: false, later: false, behind }));
    await user.click(screen.getByRole('button', { name: 'Take it off' }));
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(apply.mock.calls.at(-1)![0]).toMatchObject({ op: 'setRunning', header: 'Quay', behind: null });
  });
});

describe('The size of a label or a card (issue #450)', () => {
  it('puts words right before the page number (issue #544)', async () => {
    const user = userEvent.setup();
    const apply = vi.fn<(edit: Edit) => Promise<string | null>>(async () => null);
    render(<SettingsDialog open settings={{ paper: 'a4' }} onClose={() => {}} apply={apply} />);
    const tick = () => screen.queryByRole('checkbox', { name: /words right before the number/ });
    await user.type(screen.getByRole('textbox', { name: 'Header' }), 'Vale');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Page numbers' }), '"1"');
    // The number is at the foot, and the words are not.
    expect(tick()).toBeNull();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Where the number goes' }), 'top right');
    await user.click(tick()!);
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(apply.mock.calls.map(([edit]) => edit)).toEqual([expect.objectContaining({ op: 'setRunning', header: 'Vale', top: true, side: 'right', beside: true })]);
  });

  it('leaves out the margins and the number of a page, which have no room', async () => {
    const user = userEvent.setup();
    const apply = vi.fn<(edit: Edit) => Promise<string | null>>(async () => null);
    render(<SettingsDialog open settings={{ paper: 'a4', margin: '2.5cm' }} onClose={() => {}} apply={apply} />);
    await user.selectOptions(screen.getByRole('combobox', { name: 'Paper' }), 'Label, 63.5 × 38.1 mm, 21 to a sheet');
    expect(screen.getByRole<HTMLSelectElement>('combobox', { name: 'Margins' }).value).toBe('');
    // From one label to another, what somebody chose since stays.
    await user.selectOptions(screen.getByRole('combobox', { name: 'Margins' }), 'Narrow (1.5 cm)');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Paper' }), 'Label, 99.1 × 67.7 mm, 8 to a sheet');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    const set = (name: string, value: string) => ({ op: 'setDocSetting', rule: 'page', name, value });
    expect(apply.mock.calls.map(([edit]) => edit)).toEqual([set('paper', '(99.1mm, 67.7mm)'), set('margin', '1.5cm')]);
  });

  it('puts the address on an envelope where it goes (issue #458)', async () => {
    const user = userEvent.setup();
    const apply = vi.fn<(edit: Edit) => Promise<string | null>>(async () => null);
    render(<SettingsDialog open settings={{ paper: 'a4' }} onClose={() => {}} apply={apply} />);
    const [paper, margins] = ['Paper', 'Margins'].map((name) => screen.getByRole<HTMLSelectElement>('combobox', { name }));
    await user.selectOptions(paper!, 'Envelope DL, 220 × 110 mm');
    expect(margins!.value).toBe('(left: 10cm, top: 5cm, rest: 1cm)');
    await user.selectOptions(paper!, 'A5');
    expect(margins!.value).toBe('');
    await user.selectOptions(paper!, 'Envelope C6, 162 × 114 mm');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    const set = (name: string, value: string) => ({ op: 'setDocSetting', rule: 'page', name, value });
    expect(apply.mock.calls.map(([edit]) => edit)).toEqual([set('paper', '(162mm, 114mm)'), set('margin', '(left: 7cm, top: 5cm, rest: 1cm)')]);
  });

  it('is known again, also when it is none of the list', () => {
    const { unmount } = render(<SettingsDialog open settings={{ paper: '(85mm, 55mm)' }} onClose={() => {}} apply={async () => null} />);
    const shown = () => screen.getByRole<HTMLSelectElement>('combobox', { name: 'Paper' }).selectedOptions[0]!.textContent;
    expect(shown()).toBe('Business or place card, 85 × 55 mm');
    unmount();
    render(<SettingsDialog open settings={{ paper: '(70mm, 40mm)' }} onClose={() => {}} apply={async () => null} />);
    expect(shown()).toBe('As it is now (70 mm × 40 mm)');
  });
});

describe('The colour of the headings (issue #486)', () => {
  it('is one of the list or any other', async () => {
    const user = userEvent.setup();
    const apply = vi.fn<(edit: Edit) => Promise<string | null>>(async () => null);
    render(<SettingsDialog open settings={{}} onClose={() => {}} apply={apply} />);
    const list = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Colour of the headings' });
    await user.selectOptions(list, 'Teal');
    expect(screen.queryByLabelText('Pick a colour for the headings')).toBeNull();
    await user.selectOptions(list, 'Another colour');
    const own = screen.getByRole('textbox', { name: /^The colour of the headings/ });
    await user.clear(own);
    await user.type(own, '#C0392B');
    expect(list.selectedOptions[0]!.textContent).toBe('Another colour');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(apply.mock.calls.map(([edit]) => edit)).toEqual([{ op: 'setDocSetting', rule: 'heading text', name: 'fill', value: 'rgb("#c0392b")' }]);
  });

  it('is known again when it came from a Word file', () => {
    render(<SettingsDialog open settings={{ headingFill: 'rgb("#2E74B5")' }} onClose={() => {}} apply={async () => null} />);
    expect(screen.getByRole<HTMLInputElement>('textbox', { name: /^The colour of the headings/ }).value).toBe('#2E74B5');
  });
});
