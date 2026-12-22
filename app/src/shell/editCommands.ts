// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Undo, Redo and Select All from the Edit menu. On the desktop the menu owns Ctrl+Z
// and Ctrl+Y (Cmd+Z and Cmd+Shift+Z on a Mac), and on Windows the key
// never reached the page while the system's own items held it, so Ctrl+Z
// did nothing. The menu now sends Quoin an action, and this runs it in
// whichever editor is in use: the Typst text box undoes natively, and the
// visual editor asks the shell, which keeps its undo.
//
// Where the key does reach the page as well, the page's own handling runs
// and the menu's echo straight after is ignored, so one press never undoes
// twice.

export type EditCommand = 'undo' | 'redo' | 'select-all';

let visual: ((command: EditCommand) => void) | null = null;
let own: { box: HTMLElement; run: (command: 'undo' | 'redo') => void } | null = null;
let lastKey = -Infinity;

/** The visual editor registers its undo while it is on screen. */
export function setVisualEditCommands(run: ((command: EditCommand) => void) | null) {
  visual = run;
}

/** A panel with an undo of its own, such as the template editor's, used while the focus is in it. */
export function setPanelEditCommands(panel: typeof own) {
  own = panel;
}

/** How long after the page saw the key a menu echo is ignored, in milliseconds. */
export const ECHO_MS = 400;

export function noteEditKey(e: Pick<KeyboardEvent, 'ctrlKey' | 'metaKey' | 'altKey' | 'key'>, now = Date.now()) {
  const k = e.key.toLowerCase();
  if ((e.ctrlKey || e.metaKey) && !e.altKey && (k === 'z' || k === 'y' || k === 'a')) lastKey = now;
}

if (typeof window !== 'undefined') window.addEventListener('keydown', (e) => noteEditKey(e), true);

/** Runs Undo, Redo or Select All from the menu in the editor in use. */
export function runEditCommand(command: EditCommand, now = Date.now()) {
  if (now - lastKey < ECHO_MS) return;
  const active = document.activeElement;
  if (command !== 'select-all' && own?.box.contains(active)) return own.run(command);
  if (active instanceof HTMLTextAreaElement || (active instanceof HTMLInputElement && active.type === 'text')) {
    if (command === 'select-all') active.select();
    // execCommand is old, but it is still the one way to reach a text box's own undo.
    else document.execCommand(command);
    return;
  }
  // In a dialog, Select All means the dialog's own text, not the document behind it.
  if (active?.closest('[role="dialog"], [role="alertdialog"]')) return;
  visual?.(command);
}

/**
 * Keeps a selection inside the dialog that is open. Selecting the page
 * behind it is of no use to anyone, and with a screen reader running on
 * Linux it ends WebKitGTK's page process, unsaved writing and all (#118).
 */
export function keepInDialog(e: Event) {
  const dialog = [...document.querySelectorAll('[role="dialog"], [role="alertdialog"]')].at(-1);
  if (dialog && !(e.target instanceof Node && dialog.contains(e.target))) e.preventDefault();
}

if (typeof document !== 'undefined') document.addEventListener('selectstart', keepInDialog, true);
