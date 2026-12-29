// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The palette commands a workspace preset may pin to the top of Find
// anything (issue #42). A preset names them by id only, so it cannot run
// anything; an id not listed here is skipped with a warning. Keep the ids
// in step with App.tsx and CommandPalette.tsx.

export const PINNABLE: readonly { id: string; title: string; desktopOnly?: true }[] = [
  { id: 'save', title: 'Save' },
  { id: 'save-version', title: 'Save a version', desktopOnly: true },
  { id: 'versions', title: 'Versions', desktopOnly: true },
  { id: 'export', title: 'Export the document', desktopOnly: true },
  { id: 'print', title: 'Print', desktopOnly: true },
  { id: 'new', title: 'New document', desktopOnly: true },
  { id: 'new-from-template', title: 'New document from a template', desktopOnly: true },
  { id: 'change-template', title: 'Change the template', desktopOnly: true },
  { id: 'save-template', title: 'Save as template', desktopOnly: true },
  { id: 'open', title: 'Open a Typst file', desktopOnly: true },
  { id: 'open-folder', title: 'Open a document folder', desktopOnly: true },
  { id: 'open-published', title: 'Open a published document', desktopOnly: true },
  { id: 'import', title: 'Import a document', desktopOnly: true },
  { id: 'save-as', title: 'Save a copy', desktopOnly: true },
  { id: 'window', title: 'New window', desktopOnly: true },
  { id: 'preview', title: 'Show or hide the pages' },
  { id: 'check', title: 'Show or hide the accessibility check' },
  { id: 'focus', title: 'Enter or leave focus view' },
  { id: 'zoom-in', title: 'Zoom in' },
  { id: 'zoom-out', title: 'Zoom out' },
  { id: 'zoom-reset', title: 'Fit the page to the pane' },
  { id: 'panel-comments', title: 'Show or hide the comments' },
  { id: 'panel-outline', title: 'Show or hide the outline' },
  { id: 'preset-save', title: 'Save this layout as a preset' },
  { id: 'scheme-dark', title: 'Use the dark appearance' },
  { id: 'scheme-light', title: 'Use the light appearance' },
  { id: 'scheme-device', title: 'Follow the device’s appearance' },
  { id: 'preferences', title: 'Preferences' },
  { id: 'guide', title: 'Open the guide' },
  { id: 'shortcuts', title: 'Show keyboard shortcuts' },
];

const IDS = new Set(PINNABLE.map((p) => p.id));

export const isPinnable = (id: string) => IDS.has(id);

/** The pinnable ids in a list, once each, in its order. */
export function cleanPinned(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const out: string[] = [];
  for (const v of raw) if (typeof v === 'string' && IDS.has(v) && !out.includes(v)) out.push(v);
  return out;
}
