// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The open document's versions (issue #29): read when they are first shown
// and again after each save, each version and each change on disk. When the
// person has asked for it, every save also saves a version.

import { useCallback, useEffect, useRef, useState } from 'react';

import { useStore } from '../app/store.tsx';
import { usePublishing } from './usePublishing.ts';
import type { Publishing } from './usePublishing.ts';
import type { Version, VersionsStatus } from './versions.ts';

export interface VersionsState {
  status: VersionsStatus | null;
  versions: Version[];
  /** Whether there are older ones to show. */
  more: boolean;
  /** A version is being saved or put back. */
  busy: boolean;
  /** Why the versions could not be read, if they could not. */
  problem: string | null;
  start: (note: string, author: string) => Promise<boolean>;
  saveVersion: (note: string, author: string) => Promise<boolean>;
  restore: (version: Version) => Promise<boolean>;
  setOnSave: (on: boolean) => void;
  showOlder: () => void;
  /** Null where nothing can be published, as in a plain browser. */
  publishing: Publishing | null;
}

const why = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** `shown` is whether the panel or dialog is on screen; the list is read only then. */
export function useVersions(shown: boolean): VersionsState {
  const { backend, doc, save, unsaved, saves, replaceOnDisk, diskChanges, prefs, say } = useStore();
  const api = backend.versions;
  const root = doc?.root ?? null;
  const [status, setStatus] = useState<VersionsStatus | null>(null);
  const [versions, setVersions] = useState<Version[]>([]);
  const [more, setMore] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  /** Only the newest reading counts. */
  const asked = useRef(0);
  const author = prefs.author;

  const read = useCallback(async () => {
    if (!api || root === null) return;
    const turn = ++asked.current;
    try {
      const next = await api.status();
      const list = next.kept === 'yes' && shown ? await api.list(null) : { versions: [], more: false };
      if (turn !== asked.current) return;
      setStatus(next);
      setVersions(list.versions);
      setMore(list.more);
      setProblem(null);
    } catch (e) {
      if (turn === asked.current) setProblem(why(e));
    }
  }, [api, root, shown]);

  useEffect(() => {
    asked.current++;
    setStatus(null);
    setVersions([]);
    setMore(false);
    setProblem(null);
  }, [root]);

  useEffect(() => {
    if (shown) void read();
  }, [shown, read, diskChanges]);

  // A save has just reached the disk: save a version of it too, if asked.
  const seen = useRef(saves);
  useEffect(() => {
    if (saves === seen.current) return;
    seen.current = saves;
    if (!api) return;
    void (async () => {
      try {
        const now = await api.status();
        if (now.kept === 'yes' && now.onSave) await api.save('', author);
      } catch (e) {
        say(`The file is saved, but not as a version: ${why(e)}`, 'danger');
      }
      if (shown) await read();
    })();
  }, [saves, api, author, say, shown, read]);

  /** Saves unsaved text first, then runs `work`; false when either fails. Null from `work` is a failure already explained. */
  const run = useCallback(
    async (work: () => Promise<string | null>, failure: string): Promise<boolean> => {
      setBusy(true);
      try {
        if (unsaved.length > 0 && !(await save(true))) return false;
        const done = await work();
        if (done === null) return false;
        await read();
        say(done, 'success');
        return true;
      } catch (e) {
        await read();
        say(`${failure}: ${why(e)}`, 'danger');
        return false;
      } finally {
        setBusy(false);
      }
    },
    [unsaved, save, read, say],
  );

  const start = useCallback((note: string, name: string) => run(async () => (await api!.start(note, name), 'Saved the first version. Quoin keeps versions of this document now.'), 'Versions could not be started'), [api, run]);
  const saveVersion = useCallback(
    (note: string, name: string) =>
      run(async () => {
        const v = await api!.save(note, name);
        return v ? `Saved a version: ${v.note}.` : 'Nothing has changed since the last version.';
      }, 'The version was not saved'),
    [api, run],
  );
  const restore = useCallback(
    (version: Version) =>
      run(async () => {
        const done = await replaceOnDisk(() => api!.restore(version.id, author));
        if (!done) return null;
        return done.files.length === 0 ? 'The document is already as it was in that version.' : `The document is back to: ${version.note}.`;
      }, 'The document could not go back'),
    [api, author, replaceOnDisk, run],
  );
  const setOnSave = useCallback((on: boolean) => void api!.setOnSave(on).then(read, (e: unknown) => say(`That could not be changed: ${why(e)}`, 'danger')), [api, read, say]);
  const showOlder = useCallback(() => {
    const last = versions.at(-1);
    if (!last) return;
    const turn = asked.current;
    api!.list(last.id).then(
      (next) => {
        if (turn !== asked.current) return;
        setVersions((all) => [...all, ...next.versions]);
        setMore(next.more);
      },
      (e: unknown) => say(`Older versions could not be read: ${why(e)}`, 'danger'),
    );
  }, [api, versions, say]);

  const publishing = usePublishing({ shown, kept: status?.kept === 'yes' ? (versions[0]?.id ?? '') : null, reread: read });

  return { status, versions, more, busy, problem, publishing, start, saveVersion, restore, setOnSave, showOlder };
}
