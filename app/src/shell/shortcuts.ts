// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Every keyboard shortcut, in one place: the Keyboard shortcuts dialog, the
// palette's key labels and the shortcut tips all read from here. Keep it in
// step with App.tsx and the shell's menus (src-tauri/src/menu.rs).
//
// A shortcut is written as a chord: modifiers then one key, joined by "+",
// such as "Mod+Shift+F" or "F7". "Mod" is Ctrl, or ⌘ on a Mac. A workspace
// preset may change the keys of the commands the page owns (issue #42); the
// ones the desktop menus own, and the editor's own keys (undo, copy and the
// like), stay as they are.

import type { ShortcutGroup } from '../fairfold/dialog/ShortcutsDialog.tsx';
import { isMac } from '../ui/icons.tsx';

/** Commands with a shortcut, by the id they carry in the palette. */
export type ShortcutCommand = 'find' | 'new' | 'open' | 'open-folder' | 'window' | 'save-as' | 'export' | 'print' | 'save' | 'preferences' | 'guide' | 'shortcuts' | 'focus' | 'zoom-in' | 'zoom-out' | 'zoom-reset' | 'preview' | 'go-to-page' | 'bold' | 'italic' | 'underline' | 'highlight' | 'strike' | 'superscript' | 'subscript' | 'capitals' | 'larger' | 'smaller' | 'copy-look' | 'give-look' | 'quotation' | 'heading-1' | 'heading-2' | 'heading-3' | 'plain' | 'find-text' | 'footnote' | 'reference' | 'citation' | 'link' | 'math' | 'spelling' | 'comment' | 'save-version' | 'next-part' | 'previous-part';

/** Changed keys, by command, as a preset carries them. */
export type ShortcutOverrides = Partial<Record<ShortcutCommand, string>>;

/**
 * `inEditor` keys work only while typing in the visual editor, so the
 * palette leaves them out; its Insert bar has buttons for the dialogs.
 * `fixed` keys belong to the desktop menus, so a preset cannot change them.
 */
export const SHORTCUTS: Record<ShortcutCommand, { chord: string; does: string; desktopOnly?: true; inEditor?: true; fixed?: true }> = {
  find: { chord: 'Mod+K', does: 'Find a file or an action' },
  new: { chord: 'Mod+N', does: 'Make a new document', desktopOnly: true, fixed: true },
  open: { chord: 'Mod+O', does: 'Open a Typst file', desktopOnly: true, fixed: true },
  'open-folder': { chord: 'Mod+Shift+O', does: 'Open a document folder', desktopOnly: true, fixed: true },
  window: { chord: 'Mod+Shift+N', does: 'Open a new window', desktopOnly: true, fixed: true },
  'save-as': { chord: 'Mod+Shift+S', does: 'Save a copy of the document', desktopOnly: true, fixed: true },
  export: { chord: 'Mod+E', does: 'Export the document', desktopOnly: true, fixed: true },
  print: { chord: 'Mod+P', does: 'Print the pages', desktopOnly: true, fixed: true },
  save: { chord: 'Mod+S', does: 'Save', fixed: true },
  'save-version': { chord: 'Mod+Alt+S', does: 'Save a version', desktopOnly: true },
  'next-part': { chord: 'F6', does: 'Go to the next part of the window' },
  'previous-part': { chord: 'Shift+F6', does: 'Go to the part before' },
  focus: { chord: 'Mod+Shift+F', does: 'Enter or leave focus view' },
  preferences: { chord: 'Mod+,', does: 'Open Preferences', fixed: true },
  guide: { chord: 'F1', does: 'Open the guide beside the writing', fixed: true },
  shortcuts: { chord: 'Mod+/', does: 'Show the keyboard shortcuts', fixed: true },
  'zoom-in': { chord: 'Mod+=', does: 'Zoom in: the pages, or the writing where they are not shown' },
  'zoom-out': { chord: 'Mod+-', does: 'Zoom out' },
  'zoom-reset': { chord: 'Mod+0', does: 'Fit the page to the pane, or put the writing back to its size' },
  preview: { chord: 'Mod+\\', does: 'Show or hide the pages' },
  'go-to-page': { chord: 'Mod+G', does: 'Go to a page' },
  bold: { chord: 'Mod+B', does: 'Bold, for the selection or what you type next', inEditor: true },
  italic: { chord: 'Mod+I', does: 'Italic, for the selection or what you type next', inEditor: true },
  underline: { chord: 'Mod+U', does: 'Underline, for the selection or what you type next', inEditor: true },
  highlight: { chord: 'Mod+Shift+H', does: 'Highlight, for the selection or what you type next', inEditor: true },
  strike: { chord: 'Mod+Shift+X', does: 'Strikethrough, for the selection or what you type next', inEditor: true },
  superscript: { chord: 'Mod+Shift+P', does: 'Superscript, for the selection or what you type next', inEditor: true },
  subscript: { chord: 'Mod+Shift+B', does: 'Subscript, for the selection or what you type next', inEditor: true },
  capitals: { chord: 'Shift+F3', does: 'Capitals or small letters, for the selection or the word you are in', inEditor: true },
  larger: { chord: 'Mod+]', does: 'The next size larger, for the selection or the word you are in', inEditor: true },
  smaller: { chord: 'Mod+[', does: 'The next size smaller', inEditor: true },
  'copy-look': { chord: 'Mod+Shift+C', does: 'Copy the look of the words, such as bold or a colour', inEditor: true },
  'give-look': { chord: 'Mod+Alt+V', does: 'Give that look to the selection, or the word you are in', inEditor: true },
  quotation: { chord: 'Mod+Shift+9', does: 'Set the paragraph apart as a quotation, or back', inEditor: true },
  'heading-1': { chord: 'Mod+Alt+1', does: 'Make the paragraph a heading', inEditor: true },
  'heading-2': { chord: 'Mod+Alt+2', does: 'Make it a smaller heading', inEditor: true },
  'heading-3': { chord: 'Mod+Alt+3', does: 'Make it the smallest heading', inEditor: true },
  plain: { chord: 'Mod+Alt+0', does: 'Make it a plain paragraph again', inEditor: true },
  'find-text': { chord: 'Mod+F', does: 'Find and replace in the text', inEditor: true },
  footnote: { chord: 'Mod+Alt+F', does: 'Add a footnote', inEditor: true },
  reference: { chord: 'Mod+Alt+R', does: 'Add a cross-reference', inEditor: true },
  citation: { chord: 'Mod+Alt+C', does: 'Add a citation', inEditor: true },
  link: { chord: 'Mod+Alt+L', does: 'Make the selection a link', inEditor: true },
  math: { chord: 'Mod+Alt+M', does: 'Add an equation', inEditor: true },
  spelling: { chord: 'F7', does: 'Spellings or grammar at the cursor', inEditor: true },
  comment: { chord: 'Mod+Alt+K', does: 'Comment on the selection', inEditor: true },
};

export const COMMANDS = Object.keys(SHORTCUTS) as ShortcutCommand[];

/** The commands a preset may give other keys, in the order Preferences lists them. */
export const CUSTOMISABLE: readonly ShortcutCommand[] = COMMANDS.filter((c) => !SHORTCUTS[c].fixed);

/**
 * The keys the desktop menus own, each with the menu item it chooses (its
 * id in src-tauri/src/menu.rs). On Windows a key pressed in the page never
 * reaches the menu, so the page hands these back to it (issue #177).
 */
export const MENU_KEYS: readonly { chord: string; item: string; command?: ShortcutCommand }[] = [
  ...(
    [
      ['new', 'new-document'],
      ['window', 'new-window'],
      ['open', 'open'],
      ['open-folder', 'open-folder'],
      ['save', 'save'],
      ['save-as', 'save-as'],
      ['export', 'export-pdf'],
      ['print', 'print'],
      ['preferences', 'preferences'],
      ['guide', 'guide'],
      ['shortcuts', 'shortcuts'],
    ] as const
  ).map(([command, item]) => ({ chord: SHORTCUTS[command].chord, item, command })),
  { chord: 'Mod+W', item: 'close-window' },
  { chord: 'Mod+Q', item: 'quit' },
];

/** Keys the editor and the system keep for themselves. */
const RESERVED = ['Mod+Z', 'Mod+Shift+Z', 'Mod+Y', 'Mod+C', 'Mod+V', 'Mod+X', 'Mod+A', 'Mod+Q', 'Mod+W', 'Mod+Shift+V'];

const GROUPS: { title: string; commands: ShortcutCommand[] }[] = [
  { title: 'Anywhere', commands: ['find', 'new', 'open', 'open-folder', 'window', 'save-as', 'export', 'print', 'save', 'save-version', 'next-part', 'previous-part', 'focus', 'preferences', 'guide', 'shortcuts'] },
  { title: 'Visual editor', commands: ['bold', 'italic', 'underline', 'highlight', 'strike', 'superscript', 'subscript', 'capitals', 'larger', 'smaller', 'copy-look', 'give-look', 'quotation', 'heading-1', 'heading-2', 'heading-3', 'plain', 'find-text', 'footnote', 'reference', 'citation', 'link', 'math', 'comment', 'spelling'] },
  { title: 'Pages', commands: ['go-to-page', 'zoom-in', 'zoom-out', 'zoom-reset', 'preview'] },
];

/** What Tab and Shift+Enter do in the visual editor. These are not commands, so they are only listed. */
const TAB_KEYS = [
  { keys: ['Tab'], does: 'After words, line up what follows. Go to the next cell or a new row, the next part of a template, or put a list item under the one above' },
  { keys: ['Shift', 'Tab'], does: 'Go to the cell before, or bring a list item back out' },
  { keys: ['Esc', 'Tab'], does: 'One after the other, go from the writing to the buttons' },
  { keys: ['Alt', '↑ or ↓'], does: 'In the list of headings, move the section' },
  { keys: ['Alt', '→ or ←'], does: 'In the list of headings, put the section inside the one above, or bring it back out' },
  { keys: ['Shift', 'Enter'], does: 'Start a new line in the same paragraph' },
  { keys: ['Backspace'], does: 'At the start of a list item, bring it back out' },
];

/** Word's keys for it, on every system: Cmd+Space is the Mac's own. */
export const PLAIN_KEYS = ['Ctrl', 'Space'];
/** Word's too, for a space that keeps the words beside it on one line. */
export const FIRM_SPACE_KEYS = ['Ctrl', 'Shift', 'Space'];

interface Chord {
  mod: boolean;
  alt: boolean;
  shift: boolean;
  key: string;
}

const FUNCTION_KEY = /^F([1-9]|1[0-2])$/;

/** Reads a chord, answering null for one Quoin cannot use. */
export function parseChord(text: string): Chord | null {
  const parts = text.split('+').map((p) => p.trim());
  // "Mod++" names the plus key.
  if (text.endsWith('++')) parts.splice(parts.length - 2, 2, '+');
  const key = parts.pop() ?? '';
  const chord: Chord = { mod: false, alt: false, shift: false, key: key.length === 1 ? key.toUpperCase() : key };
  for (const p of parts) {
    const m = p.toLowerCase();
    if (m === 'mod' && !chord.mod) chord.mod = true;
    else if (m === 'alt' && !chord.alt) chord.alt = true;
    else if (m === 'shift' && !chord.shift) chord.shift = true;
    else return null;
  }
  const printable = chord.key.length === 1 && chord.key !== ' ';
  if (!printable && !FUNCTION_KEY.test(chord.key)) return null;
  // A printable key needs Ctrl or ⌘, or it would stop that character being typed.
  if (printable && !chord.mod) return null;
  return chord;
}

/** The one way of writing a chord, so two spellings compare equal. */
export function normalChord(text: string): string | null {
  const c = parseChord(text);
  if (!c) return null;
  return [c.mod && 'Mod', c.alt && 'Alt', c.shift && 'Shift', c.key].filter(Boolean).join('+');
}

/** The keys as they are shown, such as ["Ctrl", "Alt", "M"]. */
export function chordKeys(text: string): string[] {
  const c = parseChord(text);
  if (!c) return [text];
  return [c.mod && (isMac ? '⌘' : 'Ctrl'), c.alt && (isMac ? '⌥' : 'Alt'), c.shift && 'Shift', c.key].filter((k): k is string => typeof k === 'string');
}

/**
 * The key a key press names, in the form chords use. A letter is the one the
 * keyboard's own layout types: on a French one, Ctrl+A sits where Q is on an
 * English one, and must not quit. Where the layout types no Latin letter
 * (Greek, or Alt on a Mac), the key's place says which was meant. Digits
 * always go by their place, since Shift changes them.
 */
function pressedKey(e: Pick<KeyboardEvent, 'key' | 'code' | 'altKey'>): string {
  const digit = /^Digit([0-9])$/.exec(e.code);
  if (digit) return digit[1]!;
  const letter = /^Key([A-Z])$/.exec(e.code);
  const typed = e.altKey ? /^[a-z]$/i : /^[!-~]$/;
  if (letter && !typed.test(e.key)) return letter[1]!;
  return e.key.length === 1 ? e.key.toUpperCase() : e.key;
}

type Press = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'> & { getModifierState?: (k: string) => boolean };

/** A key press as a chord, or null for one that cannot be a shortcut (a lone modifier, or plain typing). */
export function chordOf(e: Press): string | null {
  if (['Control', 'Meta', 'Alt', 'Shift', 'AltGraph', 'CapsLock'].includes(e.key)) return null;
  if (e.getModifierState?.('AltGraph')) return null;
  const key = pressedKey(e);
  const text = [(e.ctrlKey || e.metaKey) && 'Mod', e.altKey && 'Alt', e.shiftKey && 'Shift', key].filter(Boolean).join('+');
  return normalChord(text);
}

/** Does the key press match the chord? Shift is not asked of keys that need it to be typed, such as "+". */
export function matches(e: Press, chord: string): boolean {
  const want = parseChord(chord);
  if (!want || e.getModifierState?.('AltGraph')) return false;
  if ((e.ctrlKey || e.metaKey) !== want.mod || e.altKey !== want.alt) return false;
  const key = pressedKey(e);
  // "=" and "+" share a key on most layouts; zoom has always taken both.
  const same = key === want.key || (want.key === '=' && key === '+');
  if (!same) return false;
  const shiftedSymbol = want.key.length === 1 && !/[A-Z0-9]/.test(want.key);
  return shiftedSymbol ? (want.shift ? e.shiftKey : true) : e.shiftKey === want.shift;
}

/**
 * Every command's chord, with a preset's overrides laid over the defaults.
 * An override that is unusable, or clashes with another command's keys, is
 * dropped and that command keeps its own keys. Two commands may swap keys.
 */
export function resolveShortcuts(overrides: ShortcutOverrides = {}): Record<ShortcutCommand, string> {
  const out = Object.fromEntries(COMMANDS.map((c) => [c, SHORTCUTS[c].chord])) as Record<ShortcutCommand, string>;
  const changed: ShortcutCommand[] = [];
  for (const c of CUSTOMISABLE) {
    const chord = overrides[c] === undefined ? null : normalChord(overrides[c]);
    if (chord && !RESERVED.includes(chord)) {
      out[c] = chord;
      changed.push(c);
    }
  }
  // Every side of a clash is dropped, not whichever came first. Dropping one
  // can bring back a default that clashes with another, so go round until none clash.
  for (;;) {
    const clashing = changed.filter((c) => out[c] !== SHORTCUTS[c].chord && COMMANDS.some((o) => o !== c && out[o] === out[c]));
    if (!clashing.length) break;
    for (const c of clashing) out[c] = SHORTCUTS[c].chord;
  }
  return out;
}

/** Can this command take this chord, given everyone else's? */
export function checkShortcut(command: ShortcutCommand, text: string, current: Record<ShortcutCommand, string>): { ok: true; chord: string } | { ok: false; why: string } {
  if (SHORTCUTS[command].fixed) return { ok: false, why: `${SHORTCUTS[command].does} keeps its keys, which the menus own.` };
  const chord = normalChord(text);
  if (!chord) return { ok: false, why: 'Use Ctrl (or ⌘) with a letter, digit or symbol, or a function key such as F7.' };
  if (RESERVED.includes(chord)) return { ok: false, why: `${chordKeys(chord).join('+')} is kept for editing.` };
  const taken = COMMANDS.find((c) => c !== command && current[c] === chord);
  if (taken) return { ok: false, why: `${chordKeys(chord).join('+')} already does: ${SHORTCUTS[taken].does.toLowerCase()}.` };
  return { ok: true, chord };
}

/** The chords in use, for code outside React (shortcut tips). App sets them from the chosen preset. */
let active = resolveShortcuts();
export function setActiveShortcuts(chords: Record<ShortcutCommand, string>) {
  active = chords;
}
export function keysOf(command: ShortcutCommand): string[] {
  return chordKeys(active[command]);
}

/** Ctrl or ⌘ and Enter, which starts a new page in the visual editor. It takes no other keys, so it is only listed. */
export const pageBreakKeys = () => [chordKeys('Mod+S')[0]!, 'Enter'];

/** Alt+Shift and an arrow, or Control+Shift on a Mac, where Option+Shift selects. They move what the cursor is in, and are only listed. */
export const moveKeys = (up: boolean) => [isMac ? 'Control' : 'Alt', 'Shift', up ? '↑' : '↓'];
/** The way a key press moves it, if it does. */
export function moveOf(e: Press): 'up' | 'down' | null {
  if (!e.shiftKey || e.metaKey || e.ctrlKey !== isMac || e.altKey === isMac) return null;
  return e.key === 'ArrowUp' ? 'up' : e.key === 'ArrowDown' ? 'down' : null;
}

/** The keys for a palette command, if it has a shortcut where Quoin is running. */
export function keysFor(id: string, desktop: boolean, chords: Record<ShortcutCommand, string> = active): string[] | undefined {
  const s = SHORTCUTS[id as ShortcutCommand] as (typeof SHORTCUTS)[ShortcutCommand] | undefined;
  return s && (desktop || !s.desktopOnly) ? chordKeys(chords[id as ShortcutCommand]) : undefined;
}

export function shortcutGroups(desktop: boolean, chords: Record<ShortcutCommand, string> = active): ShortcutGroup[] {
  const groups = GROUPS.map((g) => ({
    title: g.title,
    shortcuts: g.commands.filter((c) => desktop || !SHORTCUTS[c].desktopOnly).map((c) => ({ keys: chordKeys(chords[c]), does: SHORTCUTS[c].does })),
  }));
  groups[1]!.shortcuts.push(
    { keys: pageBreakKeys(), does: 'Start a new page' },
    { keys: moveKeys(true), does: 'Move the paragraph, picture or chapter up' },
    { keys: moveKeys(false), does: 'Move it down' },
    { keys: chordKeys('Mod+Shift+V'), does: 'Paste only the words, without their formatting' },
    { keys: PLAIN_KEYS, does: 'Take bold, colours and the like off the selection, or the word you are in' },
    { keys: FIRM_SPACE_KEYS, does: 'A space that keeps the words beside it on one line' },
  );
  groups.splice(2, 0, { title: 'Tables and lists', shortcuts: TAB_KEYS });
  return groups;
}
