// SPDX-License-Identifier: AGPL-3.0-or-later
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { Edit } from './model';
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
