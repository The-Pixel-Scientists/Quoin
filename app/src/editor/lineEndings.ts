// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A text box holds every line ending as one character, whatever the file
// has. Files made on Windows often end lines with two (CR LF). These carry
// text and positions between the file and the box, so that an edit changes
// only what was typed and every other line ending stays as it was.

const ENDING = /\r\n?/g;

/** The file's text as a text box holds it. */
export const inBox = (text: string): string => (text.includes('\r') ? text.replace(ENDING, '\n') : text);

/** Where index `at` of the file's text is in the box. */
export const toBox = (text: string, at: number): number => (text.includes('\r') ? inBox(text.slice(0, at)).length : at);

/** Where index `at` of the box is in the file's text. */
export function fromBox(text: string, at: number): number {
  if (!text.includes('\r')) return at;
  let extra = 0;
  for (const m of text.matchAll(/\r\n/g)) {
    // Each pair before `at` is one character longer in the file.
    if (m.index - extra >= at) break;
    extra++;
  }
  return at + extra;
}

/** How many characters two texts share at the start, and then at the end. */
function shared(a: string, b: string): [number, number] {
  const most = Math.min(a.length, b.length);
  let head = 0;
  while (head < most && a[head] === b[head]) head++;
  let tail = 0;
  while (tail < most - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  return [head, tail];
}

/** Where a cursor at `at` belongs after something else changed `before` to `after`: on the same words. */
export function moved(before: string, after: string, at: number): number {
  const [head, tail] = shared(before, after);
  if (at <= head) return at;
  return at >= before.length - tail ? at + after.length - before.length : head;
}

/** The file's text after the box went from showing `text` to holding `box`. */
export function edited(text: string, box: string): string {
  if (!text.includes('\r')) return box;
  const was = inBox(text);
  const [head, tail] = shared(was, box);
  // New lines end as the file's first one does.
  const ending = /\r\n?|\n/.exec(text)?.[0] ?? '\n';
  const typed = box.slice(head, box.length - tail).replaceAll('\n', ending);
  return text.slice(0, fromBox(text, head)) + typed + text.slice(fromBox(text, was.length - tail));
}
