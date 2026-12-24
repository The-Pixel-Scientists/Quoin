// SPDX-License-Identifier: AGPL-3.0-or-later
//
// F6 and Shift+F6 go from one part of the window to the next: the files,
// the buttons, the writing, each panel, and any message on screen (issue
// #265). Without them a person with no mouse presses Tab some thirty times
// to get from the writing to a panel beside it.

const PARTS = '[data-part], [data-panel]';
const TAKES_KEYS = 'a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex="0"], [contenteditable="true"]';

/** Where the keyboard last was in each part, so going back carries on there. */
const last = new WeakMap<Element, HTMLElement>();

/** Notes where the keyboard goes. Answers a function that stops it. */
export function watchParts(): () => void {
  const note = (e: FocusEvent) => {
    if (!(e.target instanceof HTMLElement)) return;
    const part = e.target.closest(PARTS);
    if (part) last.set(part, e.target);
  };
  document.addEventListener('focusin', note);
  return () => document.removeEventListener('focusin', note);
}

const seen = (el: Element) => (el.checkVisibility ? el.checkVisibility() : el.closest('[hidden]') === null);

/** What takes the keyboard when it comes to a part: where it was, the writing itself, or the first thing that can. */
function wayIn(part: Element): HTMLElement | null {
  const was = last.get(part);
  if (was && part.contains(was) && was.matches(TAKES_KEYS) && seen(was)) return was;
  // The attribute, as WebKit's own `tabIndex` is -1 for the writing.
  const all = [...part.querySelectorAll<HTMLElement>(TAKES_KEYS)].filter((el) => el.getAttribute('tabindex') !== '-1' && el.closest(PARTS) === part && seen(el));
  return all.find((el) => el.matches('[data-panel="source"] :is(.ProseMirror, textarea)')) ?? all[0] ?? null;
}

/** Moves the keyboard to the next part of the window, or the one before. A dialog keeps it. */
export function goToPart(back: boolean): void {
  if (document.querySelector('[role="dialog"], [role="alertdialog"]')) return;
  // Tools shown over the top of the writing are in its part, and come before it.
  const parts = [...document.querySelectorAll(PARTS)].filter((p) => !p.parentElement?.closest(PARTS)).flatMap((p) => [...p.querySelectorAll(PARTS), p]);
  const here = parts.findIndex((p) => p === document.activeElement?.closest(PARTS));
  const step = back ? -1 : 1;
  const from = here < 0 ? (back ? parts.length : -1) : here;
  for (let n = 1; n <= parts.length; n += 1) {
    const to = wayIn(parts[(from + step * n + parts.length * 2) % parts.length]!);
    if (to) return to.focus();
  }
}
