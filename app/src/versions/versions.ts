// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Versions of the open document (issue #29), as the shell answers them
// (src-tauri/src/versions.rs). They are git commits underneath; the
// interface calls them versions everywhere.

export interface Change {
  /** Relative to the document folder. */
  path: string;
  kind: 'added' | 'changed' | 'removed';
}

export interface Version {
  id: string;
  note: string;
  author: string;
  /** Seconds since 1970. */
  at: number;
}

export type VersionsStatus =
  | {
      kept: 'no';
      folder: { files: number; bytes: number };
      /** Why this folder cannot have versions, if it cannot. */
      refusal: string | null;
      gitAuthor: string | null;
    }
  | {
      kept: 'yes';
      /** Changed since the last version, as saved on disk. */
      changes: Change[];
      onSave: boolean;
      gitAuthor: string | null;
      /** The larger git repository's folder, when the document is part of one. */
      largerFolder: string | null;
    };

export interface VersionsBackend {
  status(): Promise<VersionsStatus>;
  /** Starts keeping versions and saves the first. */
  start(note: string, author: string): Promise<Version | null>;
  /** Saves a version; null when nothing has changed. */
  save(note: string, author: string): Promise<Version | null>;
  /** Newest first, from after the version `after`, or from the newest. */
  list(after: string | null): Promise<{ versions: Version[]; more: boolean }>;
  /** Puts the document back to a version, saving how things are first. */
  restore(id: string, author: string): Promise<{ files: string[]; savedFirst: Version | null }>;
  /** Saves a version with every save, or stops. */
  setOnSave(on: boolean): Promise<void>;
}

export function sizeOf(bytes: number): string {
  if (bytes < 1000) return bytes === 1 ? '1 byte' : `${bytes} bytes`;
  const [n, unit] = bytes < 1e6 ? [bytes / 1e3, 'KB'] : bytes < 1e9 ? [bytes / 1e6, 'MB'] : [bytes / 1e9, 'GB'];
  return `${n < 10 ? n.toFixed(1).replace(/\.0$/, '') : Math.round(n)} ${unit}`;
}

export const filesOf = (n: number) => (n === 1 ? '1 file' : `${n.toLocaleString('en-GB')} files`);

export const when = (at: number) => new Date(at * 1000).toLocaleString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', hour: '2-digit', minute: '2-digit' });
