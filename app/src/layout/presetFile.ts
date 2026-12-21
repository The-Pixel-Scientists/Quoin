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

import { TomlError, parse, stringify } from 'smol-toml';

import { BASIC_LAYOUT, PANELS } from './presets.ts';
import type { Dock, Layout, PanelId, Preset, Side } from './presets.ts';

/** The file format this version writes. Later versions may add keys. */
export const FORMAT = 1;

export interface ReadPreset {
  name: string;
  layout: Layout;
  places: Partial<Record<PanelId, Side>>;
}

export type ReadResult = { ok: true; preset: ReadPreset; warnings: string[] } | { ok: false; error: string };

export function presetToToml(preset: Pick<Preset, 'name' | 'layout' | 'places'>): string {
  const panels: Record<string, string> = {};
  for (const p of PANELS) panels[p.id] = preset.layout[p.id];
  const returns: Record<string, string> = {};
  for (const p of PANELS) {
    const side = preset.places?.[p.id];
    if (preset.layout[p.id] === 'hidden' && side) returns[p.id] = side;
  }
  const body = stringify({ name: preset.name, format: FORMAT, panels, ...(Object.keys(returns).length ? { returns } : {}) });
  return `# A Quoin workspace preset. Panels are "start", "end" or "hidden".\n${body.trimEnd()}\n`;
}

const KNOWN_KEYS = new Set(['name', 'format', 'panels', 'returns']);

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

  const layout: Layout = { ...BASIC_LAYOUT };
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
  return { ok: true, preset: { name, layout, places }, warnings };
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
