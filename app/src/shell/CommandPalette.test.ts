// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, it } from 'vitest';

import { found, score } from './CommandPalette.tsx';

it('puts whole words before the middles of others', () => {
  expect(score('Add a chart graph', 'graph')).toBeGreaterThan(score('Centre the paragraph', 'graph'));
  // Bits of words still count: part of a file’s name is a way to find it.
  expect(score('data/oldsurvey.csv', 'survey.csv')).toBeGreaterThan(0);
  expect(score('Heading 2', 'heading 2')).toBeGreaterThan(score('2 The harbours heading section', 'heading 2'));
  expect(score('Add a table', 'table picture')).toBe(0);
  expect(score('Today’s date', 'today’s')).toBeGreaterThan(0);
  expect(score('Show the comments', 'comments')).toBeGreaterThan(score('Comment on the words here…', 'comments'));
  // Signs alone are not in any name, and nothing typed is everything.
  expect(score('Add a table', '???')).toBe(0);
  expect(score('Add a table', ' ')).toBe(1);
});

it('looks past the words round what is looked for, and slips of the finger', () => {
  const names = ['Comment on the words here…', 'Add a table…', 'Add a footnote…', 'Bold', 'Add an index or a glossary…', 'Document settings…', 'Add a page break', 'Go to a page…'];
  const commands = names.map((title) => ({ id: title, group: '', title, words: title === 'Add a page break' ? 'start new' : '', run: () => {} }));
  const first = (query: string) => found(commands, query)[0]?.title;
  expect(first('add a comment')).toBe(names[0]);
  expect(first('How do I insert a footnote?')).toBe(names[2]);
  // As typed comes first, so nothing is lost by it.
  expect(found(commands, 'add').map((c) => c.title)).toEqual([names[1], names[2], names[4], names[6]]);
  for (const [typed, title] of [['tables', 1], ['fotnote', 2], ['footntoe', 2], ['foootnote', 2], ['footnate', 2], ['glosary', 4]] as const) expect(first(typed)).toBe(names[title]);
  expect(first('start on a new page')).toBe(names[6]);
  // A number that is in no name does not get in the way.
  expect(first('go to page 12')).toBe(names[7]);
  // More than one is no slip, and what a sample says of itself comes after.
  expect(found([{ id: 's', group: '', title: 'Open the sample', detail: 'with footnotes', run: () => {} }, ...commands], 'footnotes')[0]?.title).toBe(names[2]);
  // What needs a click elsewhere first comes after what does not, unless it fits better.
  const waits = { id: 'w', group: '', title: 'Change a picture', words: 'trim size alt text', later: true as const, run: () => {} };
  const paper = { id: 'p', group: '', title: 'Change the paper', words: 'trim size', run: () => {} };
  expect(found([waits, paper], 'trim size').map((c) => c.id)).toEqual(['p', 'w']);
  expect(found([waits, paper], 'picture size')[0]?.id).toBe('w');
  // Not so near that anything will do.
  expect(found(commands, 'bald eagle')).toEqual([]);
  expect(found(commands, 'macro')).toEqual([]);
  expect(found(commands, 'zzz')).toEqual([]);
});
