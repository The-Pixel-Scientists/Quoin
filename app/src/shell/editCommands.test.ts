// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, describe, expect, it, vi } from 'vitest';

import { ECHO_MS, runEditCommand, setVisualEditCommands } from './editCommands.ts';

afterEach(() => {
  setVisualEditCommands(null);
  document.body.innerHTML = '';
});

describe('Select All from the Edit menu (#114)', () => {
  it('selects a text box’s own text, and the document otherwise', () => {
    const visual = vi.fn();
    setVisualEditCommands(visual);
    const input = document.createElement('input');
    input.value = 'abc';
    document.body.append(input);
    input.focus();
    runEditCommand('select-all', Date.now() + ECHO_MS * 2);
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 3]);
    expect(visual).not.toHaveBeenCalled();
    input.blur();
    runEditCommand('select-all', Date.now() + ECHO_MS * 2);
    expect(visual).toHaveBeenCalledWith('select-all');
  });

  it('leaves the document alone while a dialog has the focus', () => {
    const visual = vi.fn();
    setVisualEditCommands(visual);
    document.body.innerHTML = '<div role="dialog"><button type="button">Choose</button></div>';
    document.querySelector('button')!.focus();
    runEditCommand('select-all', Date.now() + ECHO_MS * 2);
    expect(visual).not.toHaveBeenCalled();
  });
});

describe('selecting while a dialog is open (#118)', () => {
  /** Whether a selection beginning in `at` goes ahead. */
  const starts = (at: Node) => at.dispatchEvent(new Event('selectstart', { bubbles: true, cancelable: true }));

  it('stays inside the dialog', () => {
    document.body.innerHTML = '<p>Writing</p>';
    expect(starts(document.body)).toBe(true);
    document.body.insertAdjacentHTML('beforeend', '<div role="dialog"><p>One</p></div><div role="alertdialog"><p>Two</p></div>');
    const [writing, one, two] = document.querySelectorAll('p');
    expect(starts(document.body)).toBe(false);
    expect(starts(writing!.firstChild!)).toBe(false);
    // The one opened last is the one on top.
    expect(starts(one!)).toBe(false);
    expect(starts(two!.firstChild!)).toBe(true);
  });
});
