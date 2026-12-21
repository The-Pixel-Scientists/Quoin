// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Every keyboard shortcut, for the Keyboard shortcuts dialog. Keep it in step
// with App.tsx and the shell's menus (src-tauri/src/menu.rs).

import type { ShortcutGroup } from '../fairfold/dialog/ShortcutsDialog.tsx';
import { isMac } from '../ui/icons.tsx';

export function shortcutGroups(desktop: boolean): ShortcutGroup[] {
  const mod = isMac ? '⌘' : 'Ctrl';
  return [
    {
      title: 'Anywhere',
      shortcuts: [
        { keys: [mod, 'K'], does: 'Find a file or an action' },
        ...(desktop
          ? [
              { keys: [mod, 'N'], does: 'Make a new document' },
              { keys: [mod, 'O'], does: 'Open a Typst file' },
              { keys: [mod, 'Shift', 'O'], does: 'Open a document folder' },
              { keys: [mod, 'Shift', 'N'], does: 'Open a new window' },
              { keys: [mod, 'Shift', 'S'], does: 'Save a copy of the document' },
              { keys: [mod, 'E'], does: 'Export a PDF' },
            ]
          : []),
        { keys: [mod, 'S'], does: 'Save' },
        { keys: [mod, 'Shift', 'F'], does: 'Enter or leave focus view' },
        { keys: [mod, ','], does: 'Open Preferences' },
        { keys: [mod, '/'], does: 'Show these shortcuts' },
      ],
    },
    {
      title: 'Page preview',
      shortcuts: [
        { keys: [mod, '='], does: 'Zoom in' },
        { keys: [mod, '-'], does: 'Zoom out' },
        { keys: [mod, '0'], does: 'Fit the page to the pane' },
        { keys: [mod, '\\'], does: 'Show or hide the preview' },
      ],
    },
  ];
}
