// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The window's layout. In Expert it follows the chosen preset. Showing,
// hiding or moving a panel changes the person's own preset in place; a
// shipped preset stays read only, so there the change lasts this session
// until the person saves it as a preset of their own. Switching presets
// and back restores each exactly as it was left. In Basic the layout is
// fixed apart from showing or hiding the preview, and presets are left
// alone.
//
// In the desktop app the person's own presets are TOML files in the config
// folder (see src-tauri/src/presets.rs), read once at start; this window's
// storage keeps a copy so the first frame is right. In a browser only the
// window's storage keeps them.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { inDesktop, loadPresetFiles, savePresetFiles } from '../shell/desktop.ts';
import type { PresetFile } from '../shell/desktop.ts';
import { presetFromToml, presetToToml } from './presetFile.ts';
import type { ReadResult } from './presetFile.ts';
import type { ExportDefault } from '../shell/ExportDialog.tsx';
import { resolveShortcuts } from '../shell/shortcuts.ts';
import { INSERT_BUTTONS } from '../shell/toolbar.ts';
import type { Snippet } from '../shell/toolbar.ts';
import type { ShortcutCommand, ShortcutOverrides } from '../shell/shortcuts.ts';
import { BASIC_LAYOUT, SHIPPED, freeName, keepPresets, loadPresets, movePanel, togglePanel } from './presets.ts';
import type { Layout, PanelId, Preset, View } from './presets.ts';

export interface Workspace {
  presets: Preset[];
  current: Preset;
  layout: Layout;
  /** Every command's keys, with this preset's changes. Basic always has Quoin's own. */
  shortcuts: Record<ShortcutCommand, string>;
  /** This preset's changed keys. */
  overrides: ShortcutOverrides;
  /** Commands shown first in Find anything. Basic pins none. */
  pinned: string[];
  /** What the Export dialog starts on, if this preset says. Basic says nothing. */
  exporting?: ExportDefault;
  /** What New document starts from, if this preset says. Basic says nothing. */
  template?: string;
  /** The Insert bar's buttons, by id; undefined means all. Basic shows all. */
  toolbar?: string[];
  /** Plain text to paste from the Insert bar. Basic has none. */
  snippets: Snippet[];
  /** The layout or keys differ from a shipped preset's, and are not saved. */
  changed: boolean;
  choose: (id: string) => void;
  toggle: (panel: PanelId) => void;
  move: (panel: PanelId) => void;
  /** Gives a command other keys, or (null) its own back. Check the chord first with checkShortcut. */
  setShortcut: (command: ShortcutCommand, chord: string | null) => void;
  /** Pins a command to the top of Find anything, or unpins it. */
  setPinned: (id: string, on: boolean) => void;
  /** Sets what the Export dialog starts on, or (undefined) the last one used. */
  setExporting: (exporting: ExportDefault | undefined) => void;
  /** Sets what New document starts from, or (undefined) the person's usual choice. */
  setTemplate: (template: string | undefined) => void;
  /** Shows or hides one Insert bar button. */
  setToolbarButton: (id: string, on: boolean) => void;
  setSnippets: (snippets: Snippet[]) => void;
  saveAsPreset: () => Preset;
  rename: (id: string, name: string) => void;
  remove: (id: string) => void;
  /** Copies any preset as a new one of the person's own, and uses it. */
  duplicate: (id: string) => Preset;
  /** Drops this session's changes to a shipped or suggested preset. */
  reset: () => void;
  /** A preset as a TOML file. */
  toFile: (id: string) => { name: string; text: string };
  /** Adds a preset from a TOML file and uses it. */
  addFromFile: (text: string) => ReadResult;
}

/** Where the person's own presets are kept besides this window's storage. */
export interface PresetFolder {
  load: () => Promise<PresetFile[] | null>;
  save: (files: PresetFile[]) => Promise<void>;
}

const desktopFolder: PresetFolder = { load: loadPresetFiles, save: savePresetFiles };

const NONE: readonly Preset[] = [];

const newId = () => `own-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;

/**
 * `warn` hears about preset files in the folder that could not be read in
 * full. `folder` defaults to the config folder in the desktop app.
 */
export function useWorkspace(
  expert: boolean,
  warn?: (text: string) => void,
  folder: PresetFolder | null = inDesktop() ? desktopFolder : null,
  /** Presets the open document suggests; read only, like the shipped ones. */
  fromDocument: readonly Preset[] = NONE,
): Workspace {
  const [kept, setKept] = useState(loadPresets);
  /** This session's changes to shipped presets, by preset id. */
  const [unsaved, setUnsaved] = useState<Record<string, View>>({});
  const [basic, setBasic] = useState<View>({ layout: BASIC_LAYOUT });
  /** The folder has been read, so saving to it cannot lose anything. */
  const [read, setRead] = useState(false);
  const warned = useRef(warn);
  warned.current = warn;

  useEffect(() => keepPresets(kept), [kept]);

  useEffect(() => {
    if (!folder) return;
    let live = true;
    folder.load().then(
      (files) => {
        if (!live) return;
        if (files) {
          const own: Preset[] = [];
          for (const f of files) {
            const got = presetFromToml(f.text);
            if (!got.ok) {
              warned.current?.(`The workspace preset ${f.id}.toml was skipped. ${got.error}`);
              continue;
            }
            for (const w of got.warnings) warned.current?.(`${got.preset.name}: ${w}`);
            own.push({ id: f.id, ...got.preset });
          }
          setKept((k) => ({ current: k.current, own }));
        }
        setRead(true);
      },
      (e: unknown) => warned.current?.(`Your workspace presets could not be read: ${e instanceof Error ? e.message : String(e)}`),
    );
    return () => {
      live = false;
    };
  }, [folder]);

  useEffect(() => {
    if (!folder || !read) return;
    folder.save(kept.own.map((p) => ({ id: p.id, text: presetToToml(p) }))).catch((e: unknown) => {
      warned.current?.(`Your workspace presets could not be saved: ${e instanceof Error ? e.message : String(e)}`);
    });
  }, [folder, read, kept.own]);

  const presets = useMemo(() => [...SHIPPED, ...kept.own, ...fromDocument], [kept.own, fromDocument]);
  const current = presets.find((p) => p.id === kept.current) ?? SHIPPED[0]!;
  const view: View = expert ? (unsaved[current.id] ?? current) : basic;
  const same = (a: View, b: View) =>
    JSON.stringify(a.layout) === JSON.stringify(b.layout) && JSON.stringify(a.shortcuts ?? {}) === JSON.stringify(b.shortcuts ?? {}) && JSON.stringify(a.pinned ?? []) === JSON.stringify(b.pinned ?? []) &&
    JSON.stringify(a.exporting ?? null) === JSON.stringify(b.exporting ?? null) &&
    (a.template ?? null) === (b.template ?? null) &&
    JSON.stringify(a.toolbar ?? null) === JSON.stringify(b.toolbar ?? null) &&
    JSON.stringify(a.snippets ?? []) === JSON.stringify(b.snippets ?? []);
  const changed = expert && unsaved[current.id] !== undefined && !same(unsaved[current.id]!, current);
  const overrides = useMemo(() => (expert ? (view.shortcuts ?? {}) : {}), [expert, view.shortcuts]);
  const shortcuts = useMemo(() => resolveShortcuts(overrides), [overrides]);
  const pinned = useMemo(() => (expert ? (view.pinned ?? []) : []), [expert, view.pinned]);
  const exporting = expert ? view.exporting : undefined;
  const template = expert ? view.template : undefined;
  const toolbar = expert ? view.toolbar : undefined;
  const snippets = useMemo(() => (expert ? (view.snippets ?? []) : []), [expert, view.snippets]);

  const change = useCallback(
    (how: (v: View) => View) => {
      if (!expert) setBasic(how);
      else if (current.shipped || current.document) setUnsaved((u) => ({ ...u, [current.id]: how(u[current.id] ?? current) }));
      else setKept((k) => ({ ...k, own: k.own.map((p) => (p.id === current.id ? { ...p, ...how(p) } : p)) }));
    },
    [expert, current],
  );

  const choose = useCallback((id: string) => setKept((k) => ({ ...k, current: id })), []);
  const toggle = useCallback((panel: PanelId) => change((v) => togglePanel(v, panel)), [change]);
  const move = useCallback((panel: PanelId) => change((v) => movePanel(v, panel)), [change]);
  const setShortcut = useCallback(
    (command: ShortcutCommand, chord: string | null) =>
      change((v) => {
        const next = { ...v.shortcuts };
        if (chord === null) delete next[command];
        else next[command] = chord;
        return { ...v, shortcuts: next };
      }),
    [change],
  );
  const setPinned = useCallback(
    (id: string, on: boolean) =>
      change((v) => {
        const rest = (v.pinned ?? []).filter((p) => p !== id);
        return { ...v, pinned: on ? [...rest, id] : rest };
      }),
    [change],
  );

  const setExporting = useCallback(
    (to: ExportDefault | undefined) =>
      change((v) => {
        const next = { ...v };
        if (to) next.exporting = to;
        else delete next.exporting;
        return next;
      }),
    [change],
  );

  const setTemplate = useCallback(
    (to: string | undefined) =>
      change((v) => {
        const next = { ...v };
        if (to) next.template = to;
        else delete next.template;
        return next;
      }),
    [change],
  );

  const setToolbarButton = useCallback(
    (id: string, on: boolean) =>
      change((v) => {
        const shown = new Set(v.toolbar ?? INSERT_BUTTONS.map((b) => b.id));
        if (on) shown.add(id);
        else shown.delete(id);
        return { ...v, toolbar: INSERT_BUTTONS.map((b) => b.id).filter((b) => shown.has(b)) };
      }),
    [change],
  );
  const setSnippets = useCallback((list: Snippet[]) => change((v) => ({ ...v, snippets: list })), [change]);

  const saveAsPreset = useCallback((): Preset => {
    const preset: Preset = {
      id: newId(),
      name: freeName(`${current.name} (mine)`, presets.map((p) => p.name)),
      layout: { ...view.layout },
      places: { ...view.places },
      shortcuts: { ...view.shortcuts },
      pinned: [...(view.pinned ?? [])],
      ...(view.exporting ? { exporting: { ...view.exporting } } : {}),
      ...(view.template ? { template: view.template } : {}),
      ...(view.toolbar ? { toolbar: [...view.toolbar] } : {}),
      ...(view.snippets ? { snippets: view.snippets.map((x) => ({ ...x })) } : {}),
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

  const duplicate = useCallback(
    (id: string): Preset => {
      const from = presets.find((p) => p.id === id) ?? current;
      const shown = from.id === current.id ? view : from;
      const preset: Preset = { id: newId(), name: freeName(`${from.name} copy`, presets.map((p) => p.name)), layout: { ...shown.layout }, places: { ...shown.places }, shortcuts: { ...shown.shortcuts }, pinned: [...(shown.pinned ?? [])], ...(shown.exporting ? { exporting: { ...shown.exporting } } : {}), ...(shown.template ? { template: shown.template } : {}), ...(shown.toolbar ? { toolbar: [...shown.toolbar] } : {}), ...(shown.snippets ? { snippets: shown.snippets.map((x) => ({ ...x })) } : {}) };
      setKept((k) => ({ current: preset.id, own: [...k.own, preset] }));
      return preset;
    },
    [presets, current, view],
  );

  const reset = useCallback(() => {
    setUnsaved((u) => {
      const rest = { ...u };
      delete rest[current.id];
      return rest;
    });
  }, [current.id]);

  const toFile = useCallback(
    (id: string) => {
      const p = presets.find((x) => x.id === id) ?? current;
      const shown = p.id === current.id ? view : p;
      return { name: p.name, text: presetToToml({ name: p.name, layout: shown.layout, places: shown.places, shortcuts: shown.shortcuts, pinned: shown.pinned, exporting: shown.exporting, template: shown.template, toolbar: shown.toolbar, snippets: shown.snippets }) };
    },
    [presets, current, view],
  );

  const addFromFile = useCallback(
    (text: string): ReadResult => {
      const got = presetFromToml(text);
      if (got.ok) {
        const preset: Preset = { id: newId(), ...got.preset, name: freeName(got.preset.name, presets.map((p) => p.name)) };
        setKept((k) => ({ current: preset.id, own: [...k.own, preset] }));
        return { ...got, preset: { ...got.preset, name: preset.name } };
      }
      return got;
    },
    [presets],
  );

  return { presets, current, layout: view.layout, shortcuts, overrides, pinned, exporting, template, toolbar, snippets, changed, choose, toggle, move, setShortcut, setPinned, setExporting, setTemplate, setToolbarButton, setSnippets, saveAsPreset, rename, remove, duplicate, reset, toFile, addFromFile };
}
