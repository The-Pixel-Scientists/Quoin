// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What the Tauri shell offers the page besides documents: native dialogs,
// menu actions, recent documents and files the system asks Quoin to open.
// In a plain browser none of it is there.

import type { ShellDrop } from '../app/drops.ts';

export type MenuAction = 'undo' | 'redo' | 'select-all' | 'new-from-template' | 'change-template' | 'import' | 'reviewed' | 'send' | 'open-published' | 'find' | 'guide' | 'shortcuts' | 'licences' | 'updates' | 'rename' | 'show-folder' | 'preferences' | 'save' | 'export-pdf' | 'print' | 'save-version' | 'versions' | 'toggle-preview' | 'comments' | 'focus' | 'zoom-in' | 'zoom-out' | 'zoom-reset';

export const inDesktop = () => typeof globalThis !== 'undefined' && '__TAURI_INTERNALS__' in globalThis;

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const core = await import('@tauri-apps/api/core');
  return core.invoke<T>(command, args);
}

/** A `.typ` file, or null when the person cancels. */
export const pickDocument = () => invoke<string | null>('pick_document_command');

/** A document folder, or null when the person cancels. */
export const pickFolder = () => invoke<string | null>('pick_folder_command');

/** A document written elsewhere, to import, or null when the person cancels. */
export const pickImportFile = () => invoke<string | null>('pick_import_file');

/** Refuses, with a sentence for the person, a document that cannot be imported. */
export const checkImport = (source: string) => invoke<void>('check_import', { source });

/** A Word copy of the document that someone reviewed, or null when the person cancels. */
export const pickReviewedFile = () => invoke<string | null>('pick_reviewed_file');

/** A Word file to make a template from, or null when the person cancels. */
export const pickWordTemplate = () => invoke<string | null>('pick_word_template');

/** Where to make a new document folder, named by the person. */
export const pickNewFolder = (title?: string, name?: string) => invoke<string | null>('pick_new_folder_command', { title, name });

/** Opens the system's print dialog on what `PrintPages` holds, on sheets of this size in points. */
export const printPages = (width: number, height: number) => invoke<void>('print_pages', { width, height });

/** Where to save an export. */
export const pickSavePath = (title: string, name: string, filters: { name: string; extensions: string[] }[]) =>
  invoke<string | null>('pick_save_path', { title, name, filters });

/** Recent documents, newest first. */
export const recentDocuments = async () => (await invoke<string[] | null>('recent_files')) ?? [];

/** Paths the system asked the app to open before the page was listening. */
export const takePendingOpens = async () => (await invoke<string[] | null>('take_pending_opens')) ?? [];

/** One of the person's workspace presets as kept in the config folder. */
export interface PresetFile {
  id: string;
  text: string;
}

/** The person's own presets, or null before any have been kept. */
export const loadPresetFiles = () => invoke<PresetFile[] | null>('load_presets');

/** Keeps exactly these presets in the config folder. */
export const savePresetFiles = (files: PresetFile[]) => invoke<void>('save_presets', { files });

/** Asks where to export a preset and saves it. The path, or null if cancelled. */
export const exportPresetFile = (name: string, text: string) => invoke<string | null>('export_preset', { name, text });

/** Asks for a preset file. Its text, or null if cancelled. */
export const importPresetFile = () => invoke<string | null>('import_preset');

export const newWindow = () => invoke<void>('new_window_command');

/** Runs a desktop menu item whose keys were pressed in the page (see `MENU_KEYS`). */
export const pressMenuKey = (id: string) => invoke<void>('menu_key', { id });

/** A line of the menu a right-click opens (issue #460): the system's own, a rule between lines, or an item that `number` names. */
export type HereLine = { kind: 'cut' | 'copy' | 'paste' | 'rule' } | { kind: 'item'; number: number; label: string } | { kind: 'more'; label: string; items: { number: number; label: string }[] };

let chosenHere: ((number: number) => void) | null = null;

/** Opens the system's menu of `lines` where the pointer is, or at `at` in the page. `then` hears the item that is chosen, if one is. */
export async function menuHere(lines: HereLine[], at: [number, number] | null, then: (number: number) => void): Promise<void> {
  if (!chosenHere) await (await ownEvents())<{ number: number }>('menu://here', (e) => chosenHere?.(e.payload.number));
  chosenHere = then;
  await invoke<void>('menu_here', { lines, at });
}

/** Tells the shell whether this window holds unsaved writing, so closing it or quitting asks first. */
export const setWindowUnsaved = (unsaved: boolean) => invoke<void>('set_unsaved', { unsaved });

/** Lets this window close after the person answered; `quit` carries a quit on to the other windows. */
export const closeWindow = (quit: boolean) => invoke<void>('close_window', { quit });

/** Files dropped on this window that the shell took, which it does on Linux only. */
export async function listenForDrops(then: (drop: ShellDrop, read: (index: number) => Promise<ArrayBuffer>) => void): Promise<() => void> {
  const listen = await ownEvents();
  return listen<ShellDrop>('window://dropped', (e) => then(e.payload, (index) => invoke<ArrayBuffer>('dropped_file', { index })));
}

/**
 * Listens to what the shell says to this window. A plain `listen` from
 * Tauri hears what is said to every window, so a menu item chosen in one
 * window would act in them all.
 */
async function ownEvents() {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  const here = getCurrentWebviewWindow();
  return <T>(event: string, then: (e: { payload: T }) => void) => here.listen<T>(event, then);
}

/** Follows the shell's menus. Returns a function that stops listening. */
export async function listenToShell(handlers: {
  open: (path: string) => void;
  create: (path: string) => void;
  saveAs: (path: string) => void;
  pending: () => void;
  menu: (action: MenuAction) => void;
  changed: (files: string[]) => void;
  /** The window is closing, or Quoin quitting, with unsaved writing. */
  closeRequested?: (quitting: boolean) => void;
}): Promise<() => void> {
  const listen = await ownEvents();
  const stops = await Promise.all([
    listen<{ path: string }>('file://open', (e) => handlers.open(e.payload.path)),
    listen<{ path: string }>('file://new', (e) => handlers.create(e.payload.path)),
    listen<{ path: string }>('file://save-as', (e) => handlers.saveAs(e.payload.path)),
    listen<{ action: MenuAction }>('menu', (e) => handlers.menu(e.payload.action)),
    listen('file://pending', () => handlers.pending()),
    listen<{ files: string[] }>('document://changed', (e) => handlers.changed(e.payload.files)),
    listen<{ quitting: boolean }>('window://close-requested', (e) => handlers.closeRequested?.(e.payload.quitting === true)),
  ]);
  return () => stops.forEach((stop) => stop());
}
