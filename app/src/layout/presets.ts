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

export type PanelId = 'outline' | 'preview';
export type Dock = 'start' | 'end' | 'hidden';
export type Side = Exclude<Dock, 'hidden'>;

/** Registered panels, in their fixed order. Add new ones at the end. */
export const PANELS: readonly { id: PanelId; title: string; docks: readonly Side[] }[] = [
  { id: 'outline', title: 'Outline', docks: ['start', 'end'] },
  { id: 'preview', title: 'Page preview', docks: ['end', 'start'] },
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
}

export const SHIPPED: readonly Preset[] = [
  { id: 'writer', name: 'Writer', shipped: true, layout: { outline: 'hidden', preview: 'end' } },
  { id: 'academic', name: 'Academic', shipped: true, layout: { outline: 'start', preview: 'end' } },
  { id: 'designer', name: 'Designer', shipped: true, layout: { outline: 'hidden', preview: 'start' } },
  { id: 'editor', name: 'Editor', shipped: true, layout: { outline: 'start', preview: 'hidden' } },
  { id: 'technical', name: 'Technical', shipped: true, layout: { outline: 'end', preview: 'end' } },
];

/** Basic mode's one layout. */
export const BASIC_LAYOUT: Layout = { outline: 'hidden', preview: 'end' };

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
  const out: Layout = { ...BASIC_LAYOUT };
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

/** Hides a shown panel, or shows a hidden one where it last sat. */
export function togglePanel(view: View, panel: PanelId): View {
  const at = view.layout[panel];
  if (at === 'hidden') return { layout: { ...view.layout, [panel]: view.places?.[panel] ?? homeOf(panel) }, places: view.places ?? {} };
  return { layout: { ...view.layout, [panel]: 'hidden' }, places: { ...view.places, [panel]: at } };
}

/** Moves a shown panel to its other side. Its place on that side is fixed. */
export function movePanel(view: View, panel: PanelId): View {
  const at = view.layout[panel];
  const docks = PANELS.find((p) => p.id === panel)!.docks;
  if (at === 'hidden' || docks.length < 2) return view;
  const to = docks.find((d) => d !== at)!;
  return { layout: { ...view.layout, [panel]: to }, places: view.places ?? {} };
}

export interface View {
  layout: Layout;
  places?: Preset['places'];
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
          .map((p) => ({ id: p.id, name: p.name, layout: cleanLayout(p.layout), places: cleanPlaces(p.places) }))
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
