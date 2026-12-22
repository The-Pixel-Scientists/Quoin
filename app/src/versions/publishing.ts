// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Publishing a document's versions (issue #29), as the shell answers it
// (src-tauri/src/publish.rs). Underneath it is git push and fetch, to any
// git repository. A token goes to the shell and never comes back.

export interface Destination {
  address: string;
  kind: 'web' | 'ssh' | 'folder';
  /** Versions saved since the last publishing; null when never published from here. */
  waiting: number | null;
}

/** What would let publishing go ahead: a token, their versions first, or neither. */
export type Why = 'token' | 'behind' | 'other';

export class NotPublished extends Error {
  constructor(
    message: string,
    readonly why: Why,
  ) {
    super(message);
  }
}

export interface PublishBackend {
  destination(): Promise<Destination | null>;
  /** Answers where the token went, or null when none was given. */
  setDestination(address: string, token: string): Promise<'keychain' | 'memory' | null>;
  forgetToken(): Promise<void>;
  publish(): Promise<{ sent: boolean }>;
  /** Fetches what other people have published, leaving the document alone. */
  fetch(): Promise<void>;
  /** Adds what was fetched last to the document. */
  join(root: string, author: string): Promise<{ versions: number; files: string[] }>;
  /** Copies what is published at an address, versions and all, to a new folder. Answers as setDestination does. */
  copy(address: string, token: string, folder: string): Promise<'keychain' | 'memory' | null>;
}

export const versionsOf = (n: number) => (n === 1 ? '1 version' : `${n.toLocaleString('en-GB')} versions`);

/** A name for the folder, from the last part of an address: `report` from `https://example.org/ada/report.git`. */
export const nameFrom = (address: string) =>
  address
    .trim()
    .replace(/[\\/]+$/, '')
    .split(/[\\/:]/)
    .pop()!
    .replace(/\.git$/i, '') || 'Untitled';

/** Whether an address is a website's, which is where a token is any use. */
export const isWeb = (address: string) => /^\s*https?:/i.test(address);
