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

/** What would let publishing go ahead: a token, their versions first, settling what both changed, or none of these. */
export type Why = 'token' | 'behind' | 'clash' | 'other';

/** One place both sides changed: lines of text, empty where that side took them out, or a whole file and whether each side still has it. */
export type ClashPlace = { kind: 'words'; yours: string; theirs: string } | { kind: 'file'; yours: boolean; theirs: boolean };

export interface Clashes {
  /** The two versions these are between. */
  yours: string;
  theirs: string;
  files: { path: string; places: ClashPlace[] }[];
}

/** What to keep in one place. Both is for words only. */
export type Keep = 'yours' | 'theirs' | 'both';

/** The answers for one file, in the order of its places. */
export interface Settled {
  path: string;
  keep: Keep[];
}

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
  /** What both sides changed, once join has stopped on it. */
  clashes(): Promise<Clashes>;
  /** Adds what was fetched last, with these answers to the clashes between the two versions. */
  settle(yours: string, theirs: string, settled: Settled[], author: string): Promise<{ versions: number; files: string[] }>;
  /** Copies what is published at an address, versions and all, to a new folder. Answers as setDestination does. */
  copy(address: string, token: string, folder: string): Promise<'keychain' | 'memory' | null>;
}

export const versionsOf = (n: number) => (n === 1 ? '1 version' : `${n.toLocaleString('en-GB')} versions`);

/** The first text in three: what comes before the part that differs from the second, that part, and what comes after. Whole words. */
export function differing(text: string, other: string): [string, string, string] {
  const split = (t: string) => t.match(/\s+|\S+/g) ?? [];
  const [a, b] = [split(text), split(other)];
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let end = 0;
  while (end < a.length - start && end < b.length - start && a[a.length - 1 - end] === b[b.length - 1 - end]) end++;
  const to = a.length - end;
  return [a.slice(0, start).join(''), a.slice(start, to).join(''), a.slice(to).join('')];
}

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
