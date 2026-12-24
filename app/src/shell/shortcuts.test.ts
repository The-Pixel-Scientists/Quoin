// SPDX-License-Identifier: AGPL-3.0-or-later

import { readFileSync } from 'node:fs';

import { describe, expect, it } from 'vitest';

import { MENU_KEYS, SHORTCUTS, checkShortcut, chordKeys, chordOf, matches, moveOf, normalChord, resolveShortcuts } from './shortcuts.ts';

const press = (key: string, code: string, mods: { ctrl?: boolean; meta?: boolean; alt?: boolean; shift?: boolean } = {}) => ({
  key,
  code,
  ctrlKey: !!mods.ctrl,
  metaKey: !!mods.meta,
  altKey: !!mods.alt,
  shiftKey: !!mods.shift,
  getModifierState: () => false,
});

describe('chords (issue #42)', () => {
  it('reads one spelling of each chord, and refuses keys that would stop typing', () => {
    expect(normalChord('shift+mod+k')).toBe('Mod+Shift+K');
    expect(normalChord('Mod++')).toBe('Mod++');
    expect(normalChord('F7')).toBe('F7');
    expect(normalChord('Alt+F12')).toBe('Alt+F12');
    for (const bad of ['K', 'Shift+K', 'Mod+Mod+K', 'Mod+Hyper+K', 'Mod+Space', 'Mod+', 'F13']) expect(normalChord(bad), bad).toBeNull();
    expect(chordKeys('Mod+Alt+M')).toEqual(['Ctrl', 'Alt', 'M']);
  });

  it('matches presses by the key’s place, so Alt on a Mac still counts', () => {
    expect(matches(press('µ', 'KeyM', { meta: true, alt: true }), 'Mod+Alt+M')).toBe(true);
    expect(matches(press('m', 'KeyM', { ctrl: true }), 'Mod+Alt+M')).toBe(false);
    expect(matches(press('K', 'KeyK', { ctrl: true, shift: true }), 'Mod+K')).toBe(false);
    expect(matches(press('+', 'Equal', { ctrl: true, shift: true }), 'Mod+=')).toBe(true);
    expect(matches(press('F7', 'F7'), 'F7')).toBe(true);
    expect(chordOf(press('j', 'KeyJ', { ctrl: true }))).toBe('Mod+J');
    expect(chordOf(press('Control', 'ControlLeft', { ctrl: true }))).toBeNull();
    expect(chordOf(press('j', 'KeyJ'))).toBeNull();
  });

  it('moves a paragraph with Alt+Shift and an arrow, and with nothing else held', () => {
    expect(moveOf(press('ArrowUp', 'ArrowUp', { alt: true, shift: true }))).toBe('up');
    expect(moveOf(press('ArrowDown', 'ArrowDown', { alt: true, shift: true }))).toBe('down');
    expect(moveOf(press('ArrowLeft', 'ArrowLeft', { alt: true, shift: true }))).toBeNull();
    for (const held of [{ alt: true }, { shift: true }, { ctrl: true, shift: true }, { ctrl: true, alt: true, shift: true }]) expect(moveOf(press('ArrowUp', 'ArrowUp', held))).toBeNull();
  });

  it('goes by the letter the layout types, and by its place only where that is not a Latin one', () => {
    // French: A is where English has Q, Z where it has W. Neither may quit or close.
    expect(chordOf(press('a', 'KeyQ', { ctrl: true }))).toBe('Mod+A');
    expect(chordOf(press('z', 'KeyW', { ctrl: true }))).toBe('Mod+Z');
    expect(matches(press('q', 'KeyA', { ctrl: true }), 'Mod+Q')).toBe(true);
    // Dvorak: the comma is where English has W.
    expect(matches(press(',', 'KeyW', { ctrl: true }), 'Mod+,')).toBe(true);
    // Greek and Cyrillic type no S.
    expect(matches(press('σ', 'KeyS', { ctrl: true }), 'Mod+S')).toBe(true);
    expect(matches(press('ы', 'KeyS', { ctrl: true }), 'Mod+S')).toBe(true);
  });

  it('lays overrides over the defaults, allows swaps and drops clashes', () => {
    expect(resolveShortcuts({ find: 'Mod+Shift+F', focus: 'Mod+K' })).toMatchObject({ find: 'Mod+Shift+F', focus: 'Mod+K' });
    const clash = resolveShortcuts({ find: 'Mod+B', math: 'Mod+J', link: 'Mod+J', italic: 'Mod+Z' });
    expect(clash).toMatchObject({ find: 'Mod+K', math: 'Mod+Alt+M', link: 'Mod+Alt+L', italic: 'Mod+I' });
    // Menu keys never move.
    expect(resolveShortcuts({ save: 'Mod+J' } as never).save).toBe('Mod+S');
  });

  it('says why keys cannot be used', () => {
    const now = resolveShortcuts();
    expect(checkShortcut('math', 'Mod+Shift+E', now)).toEqual({ ok: true, chord: 'Mod+Shift+E' });
    expect(checkShortcut('math', 'Mod+S', now)).toEqual({ ok: false, why: 'Ctrl+S already does: save.' });
    expect(checkShortcut('math', 'Mod+C', now)).toEqual({ ok: false, why: 'Ctrl+C is kept for editing.' });
    expect(checkShortcut('save', 'Mod+J', now)).toMatchObject({ ok: false });
    expect(checkShortcut('math', SHORTCUTS.math.chord, now)).toMatchObject({ ok: true });
  });
});

describe('the desktop menus’ own keys (issue #177)', () => {
  it('are the same here and in the shell', () => {
    const shell = readFileSync('../src-tauri/src/menu.rs', 'utf8');
    const names = new Map([...shell.matchAll(/^const ([A-Z_]+): &str = "([^"]+)";/gm)].map((m) => [m[1]!, m[2]!]));
    const list = /MENU_KEYS: &\[\(&str, &str\)\] = &\[([^\]]+)\]/.exec(shell)![1]!;
    const theirs = [...list.matchAll(/\((\w+|"[^"]+"), "([^"]+)"\)/g)].map((m) => [m[1]!.startsWith('"') ? m[1]!.slice(1, -1) : names.get(m[1]!), m[2]!.replace('CmdOrCtrl', 'Mod')]);
    expect(theirs.length).toBeGreaterThan(8);
    expect(MENU_KEYS.map((k) => [k.item, k.chord]).sort()).toEqual(theirs.sort());
  });

  it('are every shortcut marked as fixed', () => {
    const fixed = Object.entries(SHORTCUTS).filter(([, s]) => s.fixed).map(([c]) => c);
    expect(MENU_KEYS.flatMap((k) => k.command ?? []).sort()).toEqual(fixed.sort());
  });
});
