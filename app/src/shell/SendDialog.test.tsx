// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import type { ParcelContents, Remark } from '../app/backend.ts';
import { SendDialog } from './SendDialog.tsx';

const PLAIN: ParcelContents = { files: 4, unsure: false, others: [], versions: false, fonts: [], packages: [] };
const remark: Remark = { file: 'main.typ', at: null, quote: 'Words', resolved: false, messages: [] };

function show(contents: Partial<ParcelContents>, remarks: Remark[] = []) {
  const onChoose = vi.fn();
  const props = { contents: async () => ({ ...PLAIN, ...contents }), remarks: async () => remarks, onClose: () => {}, onChoose };
  const { rerender } = render(<SendDialog open {...props} />);
  return { onChoose, reopen: () => (rerender(<SendDialog open={false} {...props} />), rerender(<SendDialog open {...props} />)), user: userEvent.setup() };
}

describe('sending a copy as one file (issue #279)', () => {
  it('asks nothing when there is nothing to choose', async () => {
    const { onChoose, user } = show({});
    expect(await screen.findByText('The writing goes, with its pictures, data, bibliography and template.')).toBeTruthy();
    expect(screen.queryAllByRole('checkbox')).toHaveLength(0);
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose).toHaveBeenCalledWith({ comments: false, others: false, versions: false });
  });

  it('sends the rest only when it is ticked, each time', async () => {
    const { onChoose, reopen, user } = show({ others: ['old.typ', 'pay.csv'], versions: true, fonts: ['Garamond'] }, [remark, remark]);
    const comments = await screen.findByRole<HTMLInputElement>('checkbox', { name: 'With the 2 comments' });
    const others = screen.getByRole<HTMLInputElement>('checkbox', { name: 'With the 2 other files in its folder' });
    const versions = screen.getByRole<HTMLInputElement>('checkbox', { name: 'With its versions' });
    expect([comments, others, versions].map((c) => c.checked)).toEqual([false, false, false]);
    expect(screen.getByText('The document does not use old.typ and pay.csv.')).toBeTruthy();
    expect(screen.getByText(/^Garamond is a font on your computer and will not go/)).toBeTruthy();
    await user.click(comments);
    await user.click(versions);
    await user.click(screen.getByRole('button', { name: 'Choose where to save' }));
    expect(onChoose).toHaveBeenCalledWith({ comments: true, others: false, versions: true });
    reopen();
    expect((await screen.findByRole<HTMLInputElement>('checkbox', { name: 'With its versions' })).checked).toBe(false);
  });

  it('says when an error keeps it from telling what the document needs', async () => {
    show({ unsure: true, files: 9 });
    expect(await screen.findByText(/All 9 files in its folder go, except hidden ones/)).toBeTruthy();
  });

  it('names a package that cannot go', async () => {
    show({ packages: ['@local/house:1.0.0'] });
    expect(await screen.findByText(/^@local\/house:1\.0\.0 is a package on your computer and will not go/)).toBeTruthy();
  });

  it('says when it cannot look through the document', async () => {
    render(<SendDialog open contents={() => Promise.reject(new Error('The folder has gone.'))} remarks={async () => []} onClose={() => {}} onChoose={() => {}} />);
    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('The folder has gone.'));
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Choose where to save' }).disabled).toBe(true);
  });
});
