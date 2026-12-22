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
