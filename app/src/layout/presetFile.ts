// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Workspace presets as TOML files (issue #42). A preset file names
// registered panels and sides only, so it cannot run anything. Anything
// Quoin does not know (a panel from a later version, a misspelt side, an
// unknown key) is skipped with a warning and the rest still loads.
//
//   # A Quoin workspace preset.
//   name = "Thesis"
//   format = 1
//
//   [panels]
//   outline = "start"
//   preview = "hidden"
//
//   # Where a hidden panel comes back when shown.
//   [returns]
//   preview = "end"
//
//   # Keys changed from Quoin's own. "Mod" is Ctrl, or ⌘ on a Mac.
//   [shortcuts]
//   math = "Mod+Shift+E"
//
//   # What the Export dialog starts on: pdf, ua-1, a-2b, a-3b, a-4, print, png
//   # or svg, and for png the pixels per inch (72, 150, 300 or 600).
//   [export]
//   format = "a-2b"
//
// and, above the tables, the commands pinned to the top of Find anything
// and the Insert bar's buttons (all of them when there is no list):
//
//   pinned = ["export", "preview"]
//   toolbar = ["footnote", "citation", "comment"]
//
// Snippets of plain text to paste, each its own table:
//
//   [[snippets]]
//   name = "Funding"
//   text = "This work was funded by …"

import { TomlError, parse, stringify } from 'smol-toml';

import { EXPORT_CHOICES, PPI } from '../shell/ExportDialog.tsx';
import type { ExportDefault } from '../shell/ExportDialog.tsx';
import { isPinnable } from '../shell/pinnable.ts';
import { INSERT_BUTTONS, SNIPPET_LIMIT, isInsertButton } from '../shell/toolbar.ts';
import type { Snippet } from '../shell/toolbar.ts';
import { CUSTOMISABLE, SHORTCUTS, normalChord, resolveShortcuts } from '../shell/shortcuts.ts';
import type { ShortcutCommand, ShortcutOverrides } from '../shell/shortcuts.ts';
import { cleanTemplateId } from '../app/prefs.ts';
import { FILLED_IN, PANELS } from './presets.ts';
import type { Dock, Layout, PanelId, Preset, Side } from './presets.ts';

/** The file format this version writes. Later versions may add keys. */
export const FORMAT = 1;

export interface ReadPreset {
  name: string;
  layout: Layout;
  places: Partial<Record<PanelId, Side>>;
  shortcuts: ShortcutOverrides;
  pinned: string[];
  exporting?: ExportDefault;
  template?: string;
  toolbar?: string[];
  snippets?: Snippet[];
}

export type ReadResult = { ok: true; preset: ReadPreset; warnings: string[] } | { ok: false; error: string };

export function presetToToml(preset: Pick<Preset, 'name' | 'layout' | 'places' | 'shortcuts' | 'exporting' | 'template' | 'snippets'> & { pinned?: readonly string[]; toolbar?: readonly string[] }): string {
  const panels: Record<string, string> = {};
  for (const p of PANELS) panels[p.id] = preset.layout[p.id];
  const returns: Record<string, string> = {};
  for (const p of PANELS) {
    const side = preset.places?.[p.id];
    if (preset.layout[p.id] === 'hidden' && side) returns[p.id] = side;
  }
  const shortcuts: Record<string, string> = {};
  for (const c of CUSTOMISABLE) {
    const chord = preset.shortcuts?.[c];
    if (chord) shortcuts[c] = chord;
  }
  const body = stringify({
    name: preset.name,
    format: FORMAT,
    ...(preset.template ? { template: preset.template } : {}),
    ...(preset.pinned?.length ? { pinned: preset.pinned } : {}),
    ...(preset.toolbar ? { toolbar: preset.toolbar } : {}),
    panels,
    ...(Object.keys(returns).length ? { returns } : {}),
    ...(Object.keys(shortcuts).length ? { shortcuts } : {}),
    ...(preset.exporting ? { export: { ...preset.exporting } } : {}),
    ...(preset.snippets?.length ? { snippets: preset.snippets.map((x) => ({ name: x.name, text: x.text })) } : {}),
  });
  return `# A Quoin workspace preset. Panels are "start", "end" or "hidden".\n${body.trimEnd()}\n`;
}

const KNOWN_KEYS = new Set(['name', 'format', 'template', 'pinned', 'toolbar', 'panels', 'returns', 'shortcuts', 'export', 'snippets']);

function table(raw: unknown): Record<string, unknown> | undefined {
  return raw && typeof raw === 'object' && !Array.isArray(raw) && !(raw instanceof Date) ? (raw as Record<string, unknown>) : undefined;
}

/** Reads a preset file. Only a file that is not TOML, or has no name, fails. */
export function presetFromToml(text: string): ReadResult {
  let data: Record<string, unknown>;
  try {
    data = parse(text) as Record<string, unknown>;
  } catch (e) {
    const where = e instanceof TomlError ? ` (line ${e.line})` : '';
    return { ok: false, error: `This is not a TOML file Quoin can read${where}.` };
  }
  const name = typeof data.name === 'string' ? data.name.trim() : '';
  if (!name) return { ok: false, error: 'The preset has no name. Add a line such as name = "Thesis".' };

  const warnings: string[] = [];
  for (const key of Object.keys(data)) if (!KNOWN_KEYS.has(key)) warnings.push(`Skipped “${key}”, which this version of Quoin does not know.`);
  if (typeof data.format === 'number' && data.format > FORMAT) warnings.push('This preset was written by a later version of Quoin. Parts of it may be skipped.');

  const layout: Layout = { ...FILLED_IN };
  const places: Partial<Record<PanelId, Side>> = {};
  const read = (section: 'panels' | 'returns', allowHidden: boolean, put: (id: PanelId, v: Dock) => void) => {
    const raw = data[section];
    if (raw === undefined) return;
    const t = table(raw);
    if (!t) {
      warnings.push(`Skipped “${section}”, which should be a table.`);
      return;
    }
    for (const [key, value] of Object.entries(t)) {
      const panel = PANELS.find((p) => p.id === key);
      if (!panel) {
        warnings.push(`Skipped the panel “${key}”, which this version of Quoin does not have.`);
        continue;
      }
      const ok = (allowHidden && value === 'hidden') || (typeof value === 'string' && (panel.docks as readonly string[]).includes(value));
      if (!ok) {
        warnings.push(`Skipped ${panel.title}: “${String(value)}” is not a place it can go.`);
        continue;
      }
      put(panel.id, value as Dock);
    }
  };
  read('panels', true, (id, v) => (layout[id] = v));
  read('returns', false, (id, v) => (places[id] = v as Side));

  const shortcuts: ShortcutOverrides = {};
  if (data.shortcuts !== undefined) {
    const t = table(data.shortcuts);
    if (!t) warnings.push('Skipped “shortcuts”, which should be a table.');
    for (const [key, value] of Object.entries(t ?? {})) {
      const command = key as ShortcutCommand;
      if (!(key in SHORTCUTS)) warnings.push(`Skipped the shortcut for “${key}”, a command this version of Quoin does not have.`);
      else if (!CUSTOMISABLE.includes(command)) warnings.push(`Skipped the shortcut for “${key}”: its keys belong to the menus and cannot change.`);
      else {
        const chord = typeof value === 'string' ? normalChord(value) : null;
        if (chord) shortcuts[command] = chord;
        else warnings.push(`Skipped the shortcut for “${key}”: “${String(value)}” is not keys Quoin can use.`);
      }
    }
  }
  const used = resolveShortcuts(shortcuts);
  for (const c of Object.keys(shortcuts) as ShortcutCommand[]) {
    if (used[c] === shortcuts[c]) continue;
    warnings.push(`Skipped the shortcut for “${c}”: ${shortcuts[c]} is kept for editing or used by another command.`);
    delete shortcuts[c];
  }
  const pinned: string[] = [];
  if (data.pinned !== undefined) {
    if (!Array.isArray(data.pinned)) warnings.push('Skipped “pinned”, which should be a list such as ["export"].');
    for (const id of Array.isArray(data.pinned) ? (data.pinned as unknown[]) : []) {
      if (typeof id === 'string' && isPinnable(id)) {
        if (!pinned.includes(id)) pinned.push(id);
      } else warnings.push(`Skipped the pinned command “${String(id)}”, which this version of Quoin does not have.`);
    }
  }
  let exporting: ExportDefault | undefined;
  if (data.export !== undefined) {
    const t = table(data.export);
    const format = t?.format;
    if (!t) warnings.push('Skipped “export”, which should be a table.');
    else if (typeof format !== 'string' || !EXPORT_CHOICES.some((c) => c.id === format)) warnings.push(`Skipped the export format “${String(format)}”, which this version of Quoin does not have.`);
    else {
      exporting = { format };
      if (t.ppi !== undefined) {
        if (PPI.includes(t.ppi as number)) exporting.ppi = t.ppi as number;
        else warnings.push(`Skipped ppi = ${String(t.ppi)}: use ${PPI.join(', ')}.`);
      }
    }
  }
  let template: string | undefined;
  if (data.template !== undefined) {
    template = cleanTemplateId(data.template);
    if (!template) warnings.push(`Skipped template = ${JSON.stringify(data.template)}: name a template by its id, such as "report".`);
  }
  let toolbar: string[] | undefined;
  if (data.toolbar !== undefined) {
    if (!Array.isArray(data.toolbar)) warnings.push('Skipped “toolbar”, which should be a list such as ["footnote"].');
    else {
      const named = new Set<string>();
      for (const id of data.toolbar as unknown[]) {
        if (typeof id === 'string' && isInsertButton(id)) named.add(id);
        else warnings.push(`Skipped the Insert bar button “${String(id)}”, which this version of Quoin does not have.`);
      }
      toolbar = INSERT_BUTTONS.map((b) => b.id).filter((id) => named.has(id));
    }
  }

  const snippets: Snippet[] = [];
  if (data.snippets !== undefined) {
    if (!Array.isArray(data.snippets)) warnings.push('Skipped “snippets”, which should be [[snippets]] tables.');
    for (const raw of Array.isArray(data.snippets) ? (data.snippets as unknown[]) : []) {
      const t = table(raw);
      const sname = typeof t?.name === 'string' ? t.name.trim() : '';
      if (!t || !sname || typeof t.text !== 'string') warnings.push('Skipped a snippet without both a name and a text.');
      else if (t.text.length > SNIPPET_LIMIT) warnings.push(`Skipped the snippet “${sname}”, which is longer than ${SNIPPET_LIMIT} characters.`);
      else snippets.push({ name: sname, text: t.text });
    }
  }
  return {
    ok: true,
    preset: { name, layout, places, shortcuts, pinned, ...(exporting ? { exporting } : {}), ...(template ? { template } : {}), ...(toolbar ? { toolbar } : {}), ...(snippets.length ? { snippets } : {}) },
    warnings,
  };
}

/** A file name for a preset: lower case letters, digits and dashes. */
export function fileNameFor(name: string): string {
  const slug = name
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 60);
  return `${slug || 'preset'}.toml`;
}
