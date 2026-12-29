// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How typed words are taken by Find anything and the guide's own search.

/** Small letters, with one space between words and no signs. */
export const plain = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}\p{M}]+/gu, ' ').trim();

/** Said round what is looked for: "how do I add a comment". */
export const AROUND = new Set('a an the my this that to of in on for with is it i me we you do does can could would how where what please want need add insert new make create put get set use change edit turn into start as from at so be if see go some all and or'.split(' '));

/** `query` without its numbers and the words that only go round it, unless there are no others. */
export function gist(query: string): string {
  const words = plain(query).split(' ');
  return words.filter((w) => !AROUND.has(w) && !/^\p{N}+$/u.test(w)).join(' ') || words.join(' ');
}

/** Whether two words differ by one letter that is wrong, missing, added or changed places with the next. */
export function nearly(one: string, other: string): boolean {
  let from = 0;
  while (from < one.length && one[from] === other[from]) from += 1;
  const [a, b] = [one.slice(from), other.slice(from)];
  return a.slice(1) === b.slice(1) || a === b.slice(1) || a.slice(1) === b || (a.slice(2) === b.slice(2) && a[0] === b[1] && a[1] === b[0]);
}
