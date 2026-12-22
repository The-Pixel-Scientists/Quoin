// SPDX-License-Identifier: AGPL-3.0-or-later

import { useCallback, useEffect, useRef, useState } from 'react';

import { useStore } from '../app/store.tsx';
import { NotPublished, versionsOf } from './publishing.ts';
import type { Destination, Why } from './publishing.ts';

export interface Publishing {
  /** Undefined until it has been read. */
  destination: Destination | null | undefined;
  /** What is happening now, in words. */
  doing: string | null;
  /** How the last attempt went, when it worked. */
  done: string | null;
  /** Why the last attempt did not work. */
  problem: { why: Why; message: string } | null;
  /** Sets the address, keeps the token if there is one, and publishes. Answers whether the address was taken, even if publishing then failed. */
  publishTo: (address: string, token: string) => Promise<boolean>;
  publish: () => Promise<boolean>;
  bringIn: () => Promise<boolean>;
  forgetToken: () => void;
  dismiss: () => void;
}

const told = (e: unknown) => ({ why: e instanceof NotPublished ? e.why : ('other' as const), message: e instanceof Error ? e.message : String(e) });

/** `kept` changes with each version, so what is waiting is counted again. */
export function usePublishing({ shown, kept, reread }: { shown: boolean; kept: string | null; reread: () => Promise<void> }): Publishing | null {
  const { backend, doc, replaceOnDisk, prefs, say } = useStore();
  const api = backend.publishing;
  const root = doc?.root ?? null;
  const open = useRef(root);
  open.current = root;
  const author = prefs.author;
  const [destination, setDestination] = useState<Destination | null>();
  const [doing, setDoing] = useState<string | null>(null);
  const [done, setDone] = useState<string | null>(null);
  const [problem, setProblem] = useState<Publishing['problem']>(null);

  useEffect(() => {
    setDestination(undefined);
    setDone(null);
    setProblem(null);
  }, [root]);

  const read = useCallback(async () => {
    if (!api) return;
    try {
      setDestination(await api.destination());
    } catch (e) {
      setDestination(null);
      setProblem(told(e));
    }
  }, [api]);

  useEffect(() => {
    if (shown && kept !== null) void read();
  }, [shown, kept, read, root]);

  const attempt = useCallback(
    async (now: string, work: () => Promise<string>) => {
      setDoing(now);
      setDone(null);
      setProblem(null);
      try {
        setDone(await work());
        return true;
      } catch (e) {
        setProblem(told(e));
        return false;
      } finally {
        await read();
        setDoing(null);
      }
    },
    [read],
  );

  const send = useCallback(async () => {
    const { sent } = await api!.publish();
    return sent ? 'Published just now.' : 'There was nothing new to publish.';
  }, [api]);

  const publish = useCallback(() => attempt('Publishing…', send), [attempt, send]);
  const publishTo = useCallback(
    async (address: string, token: string) => {
      let taken = false;
      await attempt('Publishing…', async () => {
        const place = await api!.setDestination(address, token);
        taken = true;
        const sent = await send();
        return place === 'memory' ? `${sent} This computer has no keychain that Quoin can use, so it will ask for the token again next time it starts.` : sent;
      });
      return taken;
    },
    [api, attempt, send],
  );
  const bringIn = useCallback(
    () =>
      attempt('Bringing in versions…', async () => {
        // Fetching can take a while and changes nothing, so writing goes on.
        // What is typed meanwhile is saved before the two are joined.
        const from = open.current;
        await api!.fetch();
        // So does opening another document, which these are not for.
        if (!from || open.current !== from) throw new Error('Another document was opened while versions were on their way, so nothing was brought in. Open the first one again to bring them in.');
        const came = await replaceOnDisk(() => api!.join(from, author));
        if (!came) throw new Error('Your latest changes could not be saved, so nothing was brought in.');
        await reread();
        return came.versions === 0 ? 'There are no new versions there.' : `Brought in ${versionsOf(came.versions)}.`;
      }),
    [api, attempt, author, replaceOnDisk, reread],
  );
  const forgetToken = useCallback(
    () =>
      void api!.forgetToken().then(
        () => say('The access token is no longer on this computer.', 'success'),
        (e: unknown) => say(`The token could not be removed: ${told(e).message}`, 'danger'),
      ),
    [api, say],
  );
  const dismiss = useCallback(() => {
    setDone(null);
    setProblem(null);
  }, []);

  return api ? { destination, doing, done, problem, publishTo, publish, bringIn, forgetToken, dismiss } : null;
}
