// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Every keyboard shortcut, in one place: the Keyboard shortcuts dialog, the
// palette's key labels and the shortcut tips all read from here. Keep it in
// step with App.tsx and the shell's menus (src-tauri/src/menu.rs).

import type { ShortcutGroup } from '../fairfold/dialog/ShortcutsDialog.tsx';
import { isMac } from '../ui/icons.tsx';

const mod = isMac ? '⌘' : 'Ctrl';
const alt = isMac ? '⌥' : 'Alt';

/** Commands with a shortcut, by the id they carry in the palette. */
export type ShortcutCommand = 'find' | 'new' | 'open' | 'open-folder' | 'window' | 'save-as' | 'export' | 'save' | 'preferences' | 'shortcuts' | 'focus' | 'zoom-in' | 'zoom-out' | 'zoom-reset' | 'preview' | 'bold' | 'italic' | 'footnote' | 'reference' | 'citation' | 'link' | 'math' | 'spelling';

/**
 * `inEditor` keys work only while typing in the visual editor, so the
 * palette leaves them out; its Insert bar has buttons for the dialogs.
 */
export const SHORTCUTS: Record<ShortcutCommand, { keys: string[]; does: string; desktopOnly?: true; inEditor?: true }> = {
  find: { keys: [mod, 'K'], does: 'Find a file or an action' },
  new: { keys: [mod, 'N'], does: 'Make a new document', desktopOnly: true },
  open: { keys: [mod, 'O'], does: 'Open a Typst file', desktopOnly: true },
  'open-folder': { keys: [mod, 'Shift', 'O'], does: 'Open a document folder', desktopOnly: true },
  window: { keys: [mod, 'Shift', 'N'], does: 'Open a new window', desktopOnly: true },
  'save-as': { keys: [mod, 'Shift', 'S'], does: 'Save a copy of the document', desktopOnly: true },
  export: { keys: [mod, 'E'], does: 'Export as PDF or pictures', desktopOnly: true },
  save: { keys: [mod, 'S'], does: 'Save' },
  focus: { keys: [mod, 'Shift', 'F'], does: 'Enter or leave focus view' },
  preferences: { keys: [mod, ','], does: 'Open Preferences' },
  shortcuts: { keys: [mod, '/'], does: 'Show the keyboard shortcuts' },
  'zoom-in': { keys: [mod, '='], does: 'Zoom in' },
  'zoom-out': { keys: [mod, '-'], does: 'Zoom out' },
  'zoom-reset': { keys: [mod, '0'], does: 'Fit the page to the pane' },
  preview: { keys: [mod, '\\'], does: 'Show or hide the preview' },
  bold: { keys: [mod, 'B'], does: 'Make the selection bold', inEditor: true },
  italic: { keys: [mod, 'I'], does: 'Make the selection italic', inEditor: true },
  footnote: { keys: [mod, alt, 'F'], does: 'Add a footnote', inEditor: true },
  reference: { keys: [mod, alt, 'R'], does: 'Add a cross-reference', inEditor: true },
  citation: { keys: [mod, alt, 'C'], does: 'Add a citation', inEditor: true },
  link: { keys: [mod, alt, 'L'], does: 'Make the selection a link', inEditor: true },
  math: { keys: [mod, alt, 'M'], does: 'Add an equation', inEditor: true },
  spelling: { keys: ['F7'], does: 'Spellings for the word at the cursor', inEditor: true },
};

const GROUPS: { title: string; commands: ShortcutCommand[] }[] = [
  { title: 'Anywhere', commands: ['find', 'new', 'open', 'open-folder', 'window', 'save-as', 'export', 'save', 'focus', 'preferences', 'shortcuts'] },
  { title: 'Visual editor', commands: ['bold', 'italic', 'footnote', 'reference', 'citation', 'link', 'math', 'spelling'] },
  { title: 'Page preview', commands: ['zoom-in', 'zoom-out', 'zoom-reset', 'preview'] },
];

/** The keys for a palette command, if it has a shortcut where Quoin is running. */
export function keysFor(id: string, desktop: boolean): string[] | undefined {
  const s = SHORTCUTS[id as ShortcutCommand] as (typeof SHORTCUTS)[ShortcutCommand] | undefined;
  return s && (desktop || !s.desktopOnly) ? s.keys : undefined;
}

export function shortcutGroups(desktop: boolean): ShortcutGroup[] {
  return GROUPS.map((g) => ({
    title: g.title,
    shortcuts: g.commands.filter((c) => desktop || !SHORTCUTS[c].desktopOnly).map((c) => ({ keys: SHORTCUTS[c].keys, does: SHORTCUTS[c].does })),
  }));
}
