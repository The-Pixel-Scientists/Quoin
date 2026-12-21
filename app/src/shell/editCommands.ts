// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Undo and Redo from the Edit menu. On the desktop the menu owns Ctrl+Z
// and Ctrl+Y (Cmd+Z and Cmd+Shift+Z on a Mac), and on Windows the key
// never reached the page while the system's own items held it, so Ctrl+Z
// did nothing. The menu now sends Quoin an action, and this runs it in
// whichever editor is in use: the Typst text box undoes natively, and the
// visual editor asks the shell, which keeps its undo.
//
// Where the key does reach the page as well, the page's own handling runs
// and the menu's echo straight after is ignored, so one press never undoes
// twice.

export type EditCommand = 'undo' | 'redo';

let visual: ((command: EditCommand) => void) | null = null;
let lastKey = -Infinity;

/** The visual editor registers its undo while it is on screen. */
export function setVisualEditCommands(run: ((command: EditCommand) => void) | null) {
  visual = run;
}

/** How long after the page saw the key a menu echo is ignored, in milliseconds. */
export const ECHO_MS = 400;

export function noteEditKey(e: Pick<KeyboardEvent, 'ctrlKey' | 'metaKey' | 'altKey' | 'key'>, now = Date.now()) {
  const k = e.key.toLowerCase();
  if ((e.ctrlKey || e.metaKey) && !e.altKey && (k === 'z' || k === 'y')) lastKey = now;
}

if (typeof window !== 'undefined') window.addEventListener('keydown', (e) => noteEditKey(e), true);

/** Runs Undo or Redo from the menu in the editor in use. */
export function runEditCommand(command: EditCommand, now = Date.now()) {
  if (now - lastKey < ECHO_MS) return;
  const active = document.activeElement;
  if (active instanceof HTMLTextAreaElement || (active instanceof HTMLInputElement && active.type === 'text')) {
    // execCommand is old, but it is still the one way to reach a text box's own undo.
    document.execCommand(command);
    return;
  }
  visual?.(command);
}
