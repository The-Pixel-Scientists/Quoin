// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Workspace presets (issue #42) and the fixed places of panels (issue #45,
// principle 2). The source is always in the middle. Every other panel has
// one registered place in PANELS: which side it may sit on, and its order
// there. A preset only says, for each panel, which side or hidden. So a
// panel always comes back to the same spot, nothing moves because it was
// used, and a new panel takes a new place without shifting the old ones.
//
// Shipped presets are read only. The person saves a layout as their own
// preset, kept as a TOML file (presetFile.ts, useWorkspace.ts). Basic mode has one fixed
// layout and ignores presets.

import { cleanExport } from '../shell/ExportDialog.tsx';
import { cleanTemplateId } from '../app/prefs.ts';
import type { ExportDefault } from '../shell/ExportDialog.tsx';
import { cleanPinned } from '../shell/pinnable.ts';
import { cleanSnippets, cleanToolbar } from '../shell/toolbar.ts';
import type { Snippet } from '../shell/toolbar.ts';
import { CUSTOMISABLE, normalChord } from '../shell/shortcuts.ts';
import type { ShortcutCommand, ShortcutOverrides } from '../shell/shortcuts.ts';

export type PanelId = 'outline' | 'preview' | 'comments' | 'versions' | 'slots' | 'template' | 'check';
export type Dock = 'start' | 'end' | 'hidden';
export type Side = Exclude<Dock, 'hidden'>;

/** Registered panels, in their fixed order. Add new ones at the end. */
export const PANELS: readonly { id: PanelId; title: string; docks: readonly Side[] }[] = [
  { id: 'outline', title: 'Outline', docks: ['start', 'end'] },
  { id: 'preview', title: 'Page preview', docks: ['end', 'start'] },
  { id: 'comments', title: 'Comments', docks: ['end', 'start'] },
  { id: 'versions', title: 'Versions', docks: ['end', 'start'] },
  { id: 'slots', title: 'Slots', docks: ['start', 'end'] },
  { id: 'template', title: 'Template editor', docks: ['end', 'start'] },
  { id: 'check', title: 'Accessibility check', docks: ['end', 'start'] },
];

export type Layout = Record<PanelId, Dock>;

export interface Preset {
  id: string;
  name: string;
  /** Shipped with Quoin, so read only. */
  shipped?: true;
  /** Suggested by the open document, so read only (issue #42). */
  document?: true;
  layout: Layout;
  /** Where each hidden panel sat before it was hidden, so it comes back there. */
  places?: Partial<Record<PanelId, Side>>;
  /** Keys changed from Quoin's own, by command. */
  shortcuts?: ShortcutOverrides;
  /** Palette commands shown first in Find anything. */
  pinned?: string[];
  /** What the Export dialog starts on. */
  exporting?: ExportDefault;
  /** What New document starts from (issue #42); the person's usual choice when left out. */
  template?: string;
  /** The Insert bar's buttons, by id; all of them when left out. */
  toolbar?: string[];
  /** Plain text to paste from the Insert bar. */
  snippets?: Snippet[];
}

export const SHIPPED: readonly Preset[] = [
  { id: 'writer', name: 'Writer', shipped: true, layout: { outline: 'hidden', preview: 'end', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' } },
  { id: 'academic', name: 'Academic', shipped: true, layout: { outline: 'start', preview: 'end', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' } },
  { id: 'designer', name: 'Designer', shipped: true, layout: { outline: 'hidden', preview: 'start', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' } },
  { id: 'editor', name: 'Editor', shipped: true, layout: { outline: 'start', preview: 'hidden', comments: 'end', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' } },
  { id: 'technical', name: 'Technical', shipped: true, layout: { outline: 'end', preview: 'end', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' } },
];

/** What a preset that leaves a panel out gets: the preview beside the text. */
export const FILLED_IN: Layout = { outline: 'hidden', preview: 'end', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' };

/** Basic mode's one layout: one writing page, with the pages a click away. */
export const BASIC_LAYOUT: Layout = { outline: 'hidden', preview: 'hidden', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' };

/** The panels on one side, always in their registered order. */
export function panelsAt(layout: Layout, dock: Side): PanelId[] {
  return PANELS.filter((p) => layout[p.id] === dock).map((p) => p.id);
}

/** Where a hidden panel goes when shown: its first registered side. */
export function homeOf(id: PanelId): Side {
  return PANELS.find((p) => p.id === id)!.docks[0]!;
}

/** Reads a layout from storage, keeping known panels and sides only. */
export function cleanLayout(raw: unknown): Layout {
  const out: Layout = { ...FILLED_IN };
  if (raw && typeof raw === 'object') {
    for (const p of PANELS) {
      const v = (raw as Record<string, unknown>)[p.id];
      if (v === 'hidden' || (typeof v === 'string' && (p.docks as readonly string[]).includes(v))) out[p.id] = v as Dock;
    }
  }
  return out;
}

function cleanPlaces(raw: unknown): Preset['places'] {
  const out: NonNullable<Preset['places']> = {};
  if (raw && typeof raw === 'object') {
    for (const p of PANELS) {
      const v = (raw as Record<string, unknown>)[p.id];
      if (typeof v === 'string' && (p.docks as readonly string[]).includes(v)) out[p.id] = v as Side;
    }
  }
  return out;
}

/** A view's changed keys and pinned commands, carried through a layout change. */
const keys = (view: View): Pick<View, 'shortcuts' | 'pinned' | 'exporting' | 'template' | 'toolbar' | 'snippets'> => ({
  ...(view.toolbar ? { toolbar: view.toolbar } : {}),
  ...(view.snippets ? { snippets: view.snippets } : {}),
  ...(view.shortcuts ? { shortcuts: view.shortcuts } : {}),
  ...(view.pinned ? { pinned: view.pinned } : {}),
  ...(view.exporting ? { exporting: view.exporting } : {}),
  ...(view.template ? { template: view.template } : {}),
});

/** Hides a shown panel, or shows a hidden one where it last sat. */
export function togglePanel(view: View, panel: PanelId): View {
  const at = view.layout[panel];
  if (at === 'hidden') return { ...keys(view), layout: { ...view.layout, [panel]: view.places?.[panel] ?? homeOf(panel) }, places: view.places ?? {} };
  return { ...keys(view), layout: { ...view.layout, [panel]: 'hidden' }, places: { ...view.places, [panel]: at } };
}

/** Moves a shown panel to its other side. Its place on that side is fixed. */
export function movePanel(view: View, panel: PanelId): View {
  const at = view.layout[panel];
  const docks = PANELS.find((p) => p.id === panel)!.docks;
  if (at === 'hidden' || docks.length < 2) return view;
  const to = docks.find((d) => d !== at)!;
  return { ...keys(view), layout: { ...view.layout, [panel]: to }, places: view.places ?? {} };
}

export interface View {
  layout: Layout;
  places?: Preset['places'];
  shortcuts?: ShortcutOverrides;
  pinned?: string[];
  exporting?: ExportDefault;
  template?: string;
  toolbar?: string[];
  snippets?: Snippet[];
}

/** Keeps the overrides Quoin can use: known, changeable commands with a readable chord. */
export function cleanShortcuts(raw: unknown): ShortcutOverrides {
  const out: ShortcutOverrides = {};
  if (raw && typeof raw === 'object') {
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      const chord = typeof v === 'string' ? normalChord(v) : null;
      if (chord && CUSTOMISABLE.includes(k as ShortcutCommand)) out[k as ShortcutCommand] = chord;
    }
  }
  return out;
}

const KEY = 'quoin.presets';

interface Kept {
  current: string;
  own: Preset[];
}

export function loadPresets(): Kept {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Partial<Kept>;
    const own = Array.isArray(raw.own)
      ? raw.own
          .filter((p): p is Preset => !!p && typeof p.id === 'string' && typeof p.name === 'string' && !SHIPPED.some((s) => s.id === p.id))
          .map((p) => ({ id: p.id, name: p.name, layout: cleanLayout(p.layout), places: cleanPlaces(p.places), shortcuts: cleanShortcuts(p.shortcuts), pinned: cleanPinned(p.pinned), exporting: cleanExport(p.exporting), template: cleanTemplateId(p.template), toolbar: cleanToolbar(p.toolbar), snippets: cleanSnippets(p.snippets) }))
      : [];
    const all = [...SHIPPED, ...own];
    const current = typeof raw.current === 'string' && all.some((p) => p.id === raw.current) ? raw.current : 'writer';
    return { current, own };
  } catch {
    return { current: 'writer', own: [] };
  }
}

export function keepPresets(kept: Kept) {
  try {
    localStorage.setItem(KEY, JSON.stringify(kept));
  } catch {
    // Kept for this session only.
  }
}

/** A name not yet taken: "Mine", "Mine 2", … */
export function freeName(base: string, taken: string[]): string {
  if (!taken.includes(base)) return base;
  for (let n = 2; ; n++) if (!taken.includes(`${base} ${n}`)) return `${base} ${n}`;
}
