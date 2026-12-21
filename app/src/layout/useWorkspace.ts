// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The window's layout. In Expert it follows the chosen preset. Showing,
// hiding or moving a panel changes the person's own preset in place; a
// shipped preset stays read only, so there the change lasts this session
// until the person saves it as a preset of their own. Switching presets
// and back restores each exactly as it was left. In Basic the layout is
// fixed apart from showing or hiding the preview, and presets are left
// alone.

import { useCallback, useEffect, useMemo, useState } from 'react';

import { BASIC_LAYOUT, SHIPPED, freeName, keepPresets, loadPresets, movePanel, togglePanel } from './presets.ts';
import type { Layout, PanelId, Preset, View } from './presets.ts';

export interface Workspace {
  presets: Preset[];
  current: Preset;
  layout: Layout;
  /** The layout differs from a shipped preset's, and is not saved. */
  changed: boolean;
  choose: (id: string) => void;
  toggle: (panel: PanelId) => void;
  move: (panel: PanelId) => void;
  saveAsPreset: () => Preset;
  rename: (id: string, name: string) => void;
  remove: (id: string) => void;
}

export function useWorkspace(expert: boolean): Workspace {
  const [kept, setKept] = useState(loadPresets);
  /** This session's changes to shipped presets, by preset id. */
  const [unsaved, setUnsaved] = useState<Record<string, View>>({});
  const [basic, setBasic] = useState<View>({ layout: BASIC_LAYOUT });

  useEffect(() => keepPresets(kept), [kept]);

  const presets = useMemo(() => [...SHIPPED, ...kept.own], [kept.own]);
  const current = presets.find((p) => p.id === kept.current) ?? SHIPPED[0]!;
  const view: View = expert ? (unsaved[current.id] ?? current) : basic;
  const changed = expert && unsaved[current.id] !== undefined && JSON.stringify(unsaved[current.id]!.layout) !== JSON.stringify(current.layout);

  const change = useCallback(
    (how: (v: View) => View) => {
      if (!expert) setBasic(how);
      else if (current.shipped) setUnsaved((u) => ({ ...u, [current.id]: how(u[current.id] ?? current) }));
      else setKept((k) => ({ ...k, own: k.own.map((p) => (p.id === current.id ? { ...p, ...how(p) } : p)) }));
    },
    [expert, current],
  );

  const choose = useCallback((id: string) => setKept((k) => ({ ...k, current: id })), []);
  const toggle = useCallback((panel: PanelId) => change((v) => togglePanel(v, panel)), [change]);
  const move = useCallback((panel: PanelId) => change((v) => movePanel(v, panel)), [change]);

  const saveAsPreset = useCallback((): Preset => {
    const preset: Preset = {
      id: `own-${Date.now().toString(36)}`,
      name: freeName(`${current.name} (mine)`, presets.map((p) => p.name)),
      layout: { ...view.layout },
      places: { ...view.places },
    };
    setKept((k) => ({ current: preset.id, own: [...k.own, preset] }));
    setUnsaved((u) => {
      const rest = { ...u };
      delete rest[current.id];
      return rest;
    });
    return preset;
  }, [current, presets, view]);

  const rename = useCallback((id: string, name: string) => {
    const clean = name.trim();
    if (clean) setKept((k) => ({ ...k, own: k.own.map((p) => (p.id === id ? { ...p, name: clean } : p)) }));
  }, []);

  const remove = useCallback((id: string) => {
    setKept((k) => ({ current: k.current === id ? 'writer' : k.current, own: k.own.filter((p) => p.id !== id) }));
  }, []);

  return { presets, current, layout: view.layout, changed, choose, toggle, move, saveAsPreset, rename, remove };
}
