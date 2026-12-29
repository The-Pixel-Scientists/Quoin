// SPDX-License-Identifier: AGPL-3.0-or-later
//
// What a file dropped on the window is (issue #187). The page is given what
// is in the file and its name, never where it is, so the name decides, as it
// does in the shell.

export type DropKind = 'picture' | 'data' | 'bibliography' | 'document' | 'text' | 'typst';

const KINDS: [DropKind, readonly string[]][] = [
  ['picture', ['png', 'jpg', 'jpeg', 'gif', 'svg', 'webp', 'pdf']],
  ['data', ['csv', 'tsv', 'json']],
  ['bibliography', ['bib', 'yml', 'yaml']],
  ['document', ['docx', 'docm', 'dotx', 'doc', 'odt', 'ott', 'rtf', 'md', 'markdown', 'qmd', 'rmd', 'tex', 'html', 'htm', 'xhtml', 'quoin']],
  ['text', ['txt', 'text']],
  ['typst', ['typ']],
];

/** What Quoin does with a file of this name, or null when it takes no such file. */
export function dropKind(name: string): DropKind | null {
  const ext = /\.([^.]+)$/.exec(name)?.[1]?.toLowerCase();
  return KINDS.find(([, all]) => ext !== undefined && all.includes(ext))?.[0] ?? null;
}

/** Whether a file of this name is a document sent as one file (issue #279). */
export const isParcel = (name: string) => /\.quoin$/i.test(name);

/** What can be dropped, for when something else was. */
export const CAN_DROP = 'You can drop pictures, CSV, TSV and JSON files, .bib and .yml bibliographies, plain text, and Word, LibreOffice, rich text, Markdown, LaTeX and .quoin documents and web pages.';

/** Set where the shell takes dropped files and hands them on, as it does on Linux. */
let fromShell = false;

/**
 * Whether something is being dragged that holds files. Where the shell takes
 * them, the page sees only that there is a list of addresses.
 */
export const hasFiles = (data: DataTransfer | null): data is DataTransfer => data !== null && data !== undefined && (data.types.includes('Files') || (fromShell && data.types.includes('text/uri-list')));

/** What the shell says of a drop it took: the names, and where they fell. */
export interface ShellDrop {
  files: { name: string; folder: boolean }[];
  /** It was a link from a web page, which the shell cannot hand on whole. */
  link: boolean;
  x: number;
  y: number;
}

/** Has drops the shell takes land on the page like any other. Answers how to stop. */
export function takeShellDrops(): () => void {
  fromShell = true;
  return () => {
    fromShell = false;
  };
}

/** Files as a drop holds them. */
export const asDropped = (files: File[], folder: (index: number) => boolean = () => false) =>
  ({ files, items: files.map((f, n) => ({ kind: 'file', webkitGetAsEntry: () => ({ name: f.name, isDirectory: folder(n) }) })), types: ['Files'], getData: () => '', dropEffect: 'copy' }) as unknown as DataTransfer;

/** Drops files the shell took on whatever is at the place they fell. */
export async function landShellDrop(drop: ShellDrop, read: (index: number) => Promise<ArrayBuffer>) {
  const on = document.elementFromPoint?.(drop.x, drop.y) ?? document.body;
  const files = await Promise.all(
    drop.files.map(async ({ name, folder }, n) => {
      const kind = folder ? null : dropKind(name);
      return new File(kind && kind !== 'typst' ? [await read(n)] : [], name);
    }),
  );
  const event = new MouseEvent('drop', { bubbles: true, cancelable: true, clientX: drop.x, clientY: drop.y });
  // A DataTransfer made here could not hold them either.
  Object.defineProperty(event, 'dataTransfer', { value: asDropped(files, (n) => drop.files[n]!.folder) });
  on.dispatchEvent(event);
}

/** The files in a drop, and whether a folder was among them. Read at once: a drop is empty after the first wait. */
export function filesIn(data: DataTransfer): { files: File[]; folder: boolean } {
  const folders = new Set([...(data.items ?? [])].map((i) => (i.kind === 'file' ? i.webkitGetAsEntry?.() : null)).filter((e) => e?.isDirectory).map((e) => e!.name));
  return { files: [...data.files].filter((f) => !folders.has(f.name)), folder: folders.size > 0 };
}
