// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, it, vi } from 'vitest';

import { hereMenu } from './hereMenu.ts';
import type { Command } from '../shell/CommandPalette.tsx';

const nowhere = { selected: false, words: false, link: false, table: false };
const command = (title: string, words = '', more: Partial<Command> = {}): Command => ({ id: title, group: '', title, words, run: vi.fn(), ...more });
const commands = [command('Bold'), command('Delete table', 'table remove whole'), command('Add row above', 'table insert'), command('Add row below', 'table insert'), command('Turn lines into a table', 'convert'), command('Size of the picture…'), command('Add a link…'), command('Comment on the words here…')];
const said = (here: Partial<typeof nowhere>, all = commands) => hereMenu(all, { ...nowhere, ...here }).lines.map((l) => ('label' in l ? l.label : l.kind));

it('offers what can be done where the pointer is', () => {
  const words = commands.filter((c) => !/picture|row|Delete/.test(c.title));
  expect(said({}, words)).toEqual(['paste']);
  expect(said({ words: true, selected: true }, words)).toEqual(['cut', 'copy', 'paste', 'rule', 'Comment on the words here…', 'Add a link…']);
  expect(said({ words: true, link: true }, words)).toContain('Change the link…');
  expect(said({ table: true })).toEqual(['paste', 'rule', 'Size of the picture…', 'rule', 'Add row above', 'Add row below', 'More for the table']);
});

it('offers as many rows as are selected (#464)', () => {
  const several = [command('Merge the cells', 'table selected join'), command('Add 3 rows below', 'table selected insert'), command('Add 3 rows above', 'table selected insert'), command('Add column after', 'table selected insert')];
  expect(said({ table: true, selected: true }, several)).toEqual(['cut', 'copy', 'paste', 'rule', 'Add 3 rows above', 'Add 3 rows below', 'Add column after', 'More for the table']);
});

it('leaves out what needs something else first, and does what is chosen', () => {
  const waits = command('Crop the picture…', '', { later: true });
  expect(said({}, [waits])).toEqual(['paste']);
  const { lines, run } = hereMenu(commands, { ...nowhere, table: true });
  const more = lines.find((l) => l.kind === 'more');
  expect(more).toEqual({ kind: 'more', label: 'More for the table', items: [{ number: 3, label: 'Delete table' }] });
  run(3);
  expect(commands[1]!.run).toHaveBeenCalledOnce();
  run(9);
});
