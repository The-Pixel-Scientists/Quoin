// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { ExportDialog, readExportChoice } from './ExportDialog.tsx';

describe('the export dialog (issue #23)', () => {
  beforeEach(() => localStorage.clear());

  it('offers PDF standards and pictures, PDF first', () => {
    render(<ExportDialog open onClose={() => {}} onChoose={() => {}} />);
    const radios = screen.getAllByRole('radio');
    expect(radios.map((r) => r.closest('label')?.querySelector('.font-semibold')?.textContent)).toEqual(['PDF', 'PDF/UA-1', 'PDF/A-2b', 'PDF/A-3b', 'PDF/A-4', 'PDF for a print shop', 'Booklet to print and fold', 'Labels or cards on sheets', 'PNG pictures', 'SVG pictures', 'Web page', 'Word document', 'PowerPoint slides', 'EPUB book', 'LaTeX']);
    expect(screen.getAllByRole('radio')[0]).toHaveProperty('checked', true);
  });

  it('leads with what most people want in Basic, with the rest a step away (issue #175)', async () => {
    const labels = () => screen.getAllByRole('radio').map((r) => r.closest('label')?.querySelector('.font-semibold')?.textContent);
    const { unmount } = render(<ExportDialog open expert={false} onClose={() => {}} onChoose={() => {}} />);
    const user = userEvent.setup();
    const common = ['PDF', 'Word document', 'PowerPoint slides', 'Web page'];
    expect(labels()).toEqual(common);
    const more = screen.getByRole('button', { name: /^More formats/ });
    await user.click(more);
    expect(labels()).toHaveLength(15);
    const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => v.id)).toEqual([]);
    await user.click(more);
    expect(labels()).toEqual(common);
    unmount();

    // The one used last time is never hidden.
    localStorage.setItem('quoin.export', JSON.stringify({ id: 'epub', ppi: 150 }));
    render(<ExportDialog open expert={false} onClose={() => {}} onChoose={() => {}} />);
    expect(screen.getByRole('radio', { name: /^EPUB book/ })).toHaveProperty('checked', true);
  });

  it('starts on the choice that was asked for by name, and forgets it after (issue #443)', async () => {
    const onChoose = vi.fn();
    render(<ExportDialog open start="booklet" expert={false} preset={{ format: 'docx' }} onClose={() => {}} onChoose={onChoose} />);
    expect(screen.getByRole('radio', { name: /^Booklet/ })).toHaveProperty('checked', true);
    await userEvent.setup().click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose).toHaveBeenCalledWith(expect.objectContaining({ ext: 'pdf', format: { kind: 'booklet' } }));
    expect(readExportChoice()).toEqual({ id: 'pdf', ppi: 150 });

    // It is all there is to look at, with the others a step away.
    expect(screen.getAllByRole('radio')).toHaveLength(1);
    await userEvent.setup().click(screen.getByRole('button', { name: 'Export as something else' }));
    expect(screen.getAllByRole('radio')).toHaveLength(15);
    expect(screen.getByRole('radio', { name: /^Booklet/ })).toHaveProperty('checked', true);
  });

  it('puts labels on sheets, from where the last ones came off (issue #450)', async () => {
    const onChoose = vi.fn();
    const label = { width: 180, height: 108 };
    const { rerender } = render(<ExportDialog open start="labels" page={label} onClose={() => {}} onChoose={onChoose} />);
    const user = userEvent.setup();
    const at = screen.getByRole('spinbutton', { name: /^Start at label number/ });
    await user.clear(at);
    await user.type(at, '8');
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose).toHaveBeenLastCalledWith(expect.objectContaining({ ext: 'pdf', format: { kind: 'labels', first: 8 } }));
    await user.clear(at);
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose).toHaveBeenLastCalledWith(expect.objectContaining({ format: { kind: 'labels', first: 1 } }));

    // A4 pages fill a sheet each.
    onChoose.mockClear();
    rerender(<ExportDialog open start="labels" page={{ width: 595.28, height: 841.89 }} onClose={() => {}} onChoose={onChoose} />);
    expect(screen.getByRole('status').textContent).toMatch(/too large.*under Paper in Settings/);
    expect(screen.queryByRole('spinbutton')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose).not.toHaveBeenCalled();
    rerender(<ExportDialog open start="labels" page={{ width: 419.53, height: 595.28 }} onClose={() => {}} onChoose={onChoose} />);
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('asks for a resolution for pictures and remembers the choice', async () => {
    const onChoose = vi.fn();
    const { unmount } = render(<ExportDialog open onClose={() => {}} onChoose={onChoose} />);
    const user = userEvent.setup();
    expect(screen.queryByRole('combobox', { name: 'Resolution' })).toBeNull();
    await user.click(screen.getByRole('radio', { name: /^PNG pictures/ }));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Resolution' }), '300');
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose).toHaveBeenCalledWith(expect.objectContaining({ ext: 'png', format: { kind: 'png', ppi: 300 } }));
    expect(readExportChoice()).toEqual({ id: 'png', ppi: 300 });
    unmount();
    render(<ExportDialog open onClose={() => {}} onChoose={() => {}} />);
    expect(screen.getByRole('radio', { name: /^PNG pictures/ })).toHaveProperty('checked', true);
  });

  it('goes on with Enter, from the choice that has the keyboard', async () => {
    const onChoose = vi.fn();
    render(<ExportDialog open expert={false} onClose={() => {}} onChoose={onChoose} />);
    const user = userEvent.setup();
    expect(document.activeElement).toBe(screen.getByRole('radio', { name: /^PDF/ }));
    await user.keyboard('{ArrowDown}{Enter}');
    expect(onChoose).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ ext: 'docx' }));
    // On a button it is that button's own.
    screen.getByRole('button', { name: /^More formats/ }).focus();
    await user.keyboard('{Enter}');
    expect(screen.getByRole('radio', { name: /^EPUB book/ })).toBeTruthy();
    expect(onChoose).toHaveBeenCalledOnce();
  });

  it('sends a standard with the PDF', async () => {
    const onChoose = vi.fn();
    render(<ExportDialog open onClose={() => {}} onChoose={onChoose} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole('radio', { name: /^PDF\/A-2b/ }));
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose).toHaveBeenCalledWith(expect.objectContaining({ ext: 'pdf', format: { kind: 'pdf', standard: 'a-2b' } }));
  });

  it('has no axe violations', async () => {
    render(<ExportDialog open onClose={() => {}} onChoose={() => {}} />);
    const result = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(result.violations.map((v) => v.id)).toEqual([]);
  });

  it('starts on the workspace preset’s choice over the last one used (issue #42)', () => {
    localStorage.setItem('quoin.export', JSON.stringify({ id: 'svg', ppi: 150 }));
    render(<ExportDialog open onClose={() => {}} onChoose={() => {}} preset={{ format: 'png', ppi: 600 }} />);
    expect(screen.getByRole('radio', { name: /^PNG pictures/ })).toHaveProperty('checked', true);
    expect((screen.getByRole('combobox', { name: 'Resolution' }) as HTMLSelectElement).value).toBe('600');
  });

  it('sends comments in a Word file or a PDF only when asked to, each time (issues #278 and #287)', async () => {
    const onChoose = vi.fn();
    const remark = { file: 'main.typ', at: null, quote: 'One', resolved: false, messages: [{ author: 'Ada', at: '', text: 'Why?' }] };
    const remarks = async () => [remark, { ...remark, resolved: true }];
    const { rerender } = render(<ExportDialog open onClose={() => {}} onChoose={onChoose} remarks={remarks} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole('checkbox', { name: /^With the 2 comments/ }));
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose.mock.lastCall![0]).toMatchObject({ id: 'pdf', format: { kind: 'pdf', comments: true } });
    // One made to a standard never has them.
    await user.click(screen.getByRole('radio', { name: /^PDF\/A-2b/ }));
    expect(screen.queryByRole('checkbox')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose.mock.lastCall![0].format).toEqual({ kind: 'pdf', standard: 'a-2b' });
    rerender(<ExportDialog open={false} onClose={() => {}} onChoose={onChoose} remarks={remarks} />);
    localStorage.clear();
    rerender(<ExportDialog open onClose={() => {}} onChoose={onChoose} remarks={remarks} />);
    await user.click(screen.getByRole('radio', { name: /^Word document/ }));
    const tick = await screen.findByRole<HTMLInputElement>('checkbox', { name: /^With the 2 comments.*settled/ });
    expect(tick.checked).toBe(false);
    await user.click(tick);
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose.mock.lastCall![0]).toMatchObject({ id: 'docx', format: { kind: 'docx', comments: true } });
    rerender(<ExportDialog open={false} onClose={() => {}} onChoose={onChoose} remarks={remarks} />);
    rerender(<ExportDialog open onClose={() => {}} onChoose={onChoose} remarks={remarks} />);
    expect((await screen.findByRole<HTMLInputElement>('checkbox')).checked).toBe(false);
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose.mock.lastCall![0]).toMatchObject({ format: { kind: 'docx' } });
    expect(onChoose.mock.lastCall![0].format).not.toHaveProperty('comments');
  });

  it('offers a smaller file where the pictures weigh a lot (issue #411)', async () => {
    const onChoose = vi.fn();
    const chosen = () => (onChoose.mock.calls.at(-1)![0] as { format: unknown }).format;
    const tick = () => screen.queryByRole<HTMLInputElement>('checkbox', { name: /^Smaller file/ });
    const dialog = (bytes: number) => <ExportDialog key={bytes} open onClose={() => {}} onChoose={onChoose} heavy={async () => bytes} />;
    const { rerender } = render(dialog(81_700_000));
    const user = userEvent.setup();
    const go = () => user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect((await screen.findByRole('checkbox', { name: /^Smaller file/ })).closest('label')!.textContent).toContain('82 MB');
    // Off until it is asked for.
    await go();
    expect(chosen()).toEqual({ kind: 'pdf' });
    await user.click(tick()!);
    await go();
    expect(chosen()).toEqual({ kind: 'pdf', smaller: true });
    // Not for a print shop or an archive.
    for (const name of [/^PDF for a print shop/, /^PDF.A-2b/, /^LaTeX/]) {
      await user.click(screen.getByRole('radio', { name }));
      expect(tick()).toBeNull();
      await go();
      expect(chosen()).not.toHaveProperty('smaller');
    }
    rerender(dialog(900_000));
    await user.click(screen.getByRole('radio', { name: /^Word/ }));
    expect(tick()).toBeNull();
  });
});
