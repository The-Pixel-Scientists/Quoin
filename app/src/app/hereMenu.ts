// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What a right-click in the writing offers (issue #460): what Find anything
// has for where the cursor is, in the order people look for it. The shell
// draws it as a menu of the system's own.

import type { HereLine } from '../shell/desktop.ts';
import type { Command } from '../shell/CommandPalette.tsx';

/** Those at the top for some words, a list, a picture and a table, by their names in Find anything. */
const WORDS = ['Comment on the words here…', 'Add a link…', 'Language of the words…'];
const LIST = ['Put the item under the one above', 'Bring the item back out'];
const PICTURE = ['Size of the picture…', 'Crop the picture…', 'Turn the picture to the right', 'Replace the picture…', 'Alt text of the picture…', 'Put the picture beside the one above', 'Take the picture out of its row'];
/** With several cells selected, as many are added: "Add 3 rows below". */
const TABLE = [/^Add (\d+ )?rows? above$/, /^Add (\d+ )?rows? below$/, /^Add (\d+ )?columns? before$/, /^Add (\d+ )?columns? after$/];

/** Where the cursor is, or what is selected. */
export interface Here {
  /** Something is selected, to cut or copy. */
  selected: boolean;
  /** There are words to link or comment on. */
  words: boolean;
  /** They are a link already. */
  link: boolean;
  /** It is in a table. */
  table: boolean;
}

/** The menu for `here`, and what each of its numbers does. */
export function hereMenu(commands: readonly Command[], here: Here): { lines: HereLine[]; run: (number: number) => void } {
  const done: Command[] = [];
  const item = (command: Command, label = command.title) => ({ number: done.push(command) - 1, label });
  const named = (names: readonly (string | RegExp)[]) => names.flatMap((name) => commands.find((c) => (typeof name === 'string' ? c.title === name : name.test(c.title)) && !c.later) ?? []);
  const groups: HereLine[][] = [[...(here.selected ? [{ kind: 'cut' as const }, { kind: 'copy' as const }] : []), { kind: 'paste' }]];
  const add = (some: readonly Command[], label?: (c: Command) => string) => groups.push(some.map((c) => ({ kind: 'item', ...item(c, label?.(c)) })));
  if (here.words) add(named(WORDS), (c) => (c.title !== 'Add a link…' ? c.title : here.link ? 'Change the link…' : c.title));
  add(named(PICTURE));
  add(named(LIST));
  if (here.table) {
    const first = named(TABLE);
    add(first);
    const rest = commands.filter((c) => /^table\b/.test(c.words ?? '') && !first.includes(c) && !c.later);
    if (rest.length > 0) groups.at(-1)!.push({ kind: 'more', label: 'More for the table', items: rest.map((c) => item(c)) });
  }
  const lines = groups.filter((g) => g.length > 0).flatMap((g, n): HereLine[] => (n > 0 ? [{ kind: 'rule' }, ...g] : g));
  return { lines, run: (number) => done[number]?.run() };
}
