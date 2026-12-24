// SPDX-License-Identifier: AGPL-3.0-or-later
//
// New versions of Quoin (issue #35). A little after it opens, Quoin looks
// once for a newer version and says so in a short message; Help, Check for
// Updates looks at once. Nothing is put in until the person says so, and
// never while they have writing that is not saved. Preferences has the
// switch for the look at the start.

import { useEffect, useRef, useState } from 'react';

import { useStore } from '../app/store.tsx';
import type { NewVersion, UpdateStatus } from '../app/backend.ts';
import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';

const RELEASES = 'github.com/The-Pixel-Scientists/Quoin/releases';
const said = (e: unknown) => (e instanceof Error ? e.message : String(e));

type Found = 'looking' | 'none' | { version: NewVersion } | { failed: string };

/** Says once that there is a new version, with a button that shows it. */
export function useUpdateNotice(show: () => void) {
  const { backend, say } = useStore();
  const link = backend.updates;
  const latest = useRef({ say, show });
  useEffect(() => {
    latest.current = { say, show };
  });
  useEffect(() => {
    if (!link) return;
    let live = true;
    let stop: (() => void) | undefined;
    link
      .onFound((v) => latest.current.say(`Quoin ${v.version} is out.`, 'neutral', false, { label: 'See it', run: () => latest.current.show() }))
      .then((s) => (live ? (stop = s) : s()), () => undefined);
    return () => {
      live = false;
      stop?.();
    };
  }, [link]);
}

export function UpdateDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  return open ? <Updating onClose={onClose} /> : null;
}

function Updating({ onClose }: { onClose: () => void }) {
  const link = useStore().backend.updates;
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [found, setFound] = useState<Found>('looking');
  const [installing, setInstalling] = useState<'no' | 'now' | 'in'>('no');
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    if (!link) return;
    let live = true;
    const look = async () => {
      const now = await link.status();
      if (!live) return;
      setStatus(now);
      if (now.decided === 'unavailable' || now.decided === 'policy') return;
      const version = await link.check();
      if (live) setFound(version ? { version } : 'none');
    };
    look().catch((e: unknown) => live && setFound({ failed: said(e) }));
    return () => {
      live = false;
    };
  }, [link]);

  const install = async () => {
    setProblem(null);
    setInstalling('now');
    try {
      // Quoin restarts here, unless someone went back to writing in another window.
      await link!.install();
      setInstalling('in');
    } catch (e) {
      setProblem(said(e));
      setInstalling('no');
    }
  };

  const version = typeof found === 'object' && 'version' in found ? found.version : null;
  const busy = installing === 'now';
  const asked = status?.decided === 'policy' || status?.decided === 'unavailable';
  const here = status && `You have Quoin ${status.currentVersion}.`;
  const words = !status && found === 'looking' ? 'Looking for a newer version…'
    : status?.decided === 'policy' ? `${here} Your organisation manages updates to it.`
    : status?.decided === 'unavailable' ? `${here} This copy was built from source, so it does not look for updates.`
    : found === 'looking' ? 'Looking for a newer version…'
    : found === 'none' ? `${here} That is the newest version.`
    : version ? `${here}${status?.installs ? ' Installing the new one closes Quoin and opens it again.' : ` Download the new one from ${RELEASES} and install it as you did this one.`}`
    : (found as { failed: string }).failed;

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && onClose()}
      title={version ? `Quoin ${version.version} is out` : 'Updates'}
      actions={
        version && status?.installs && !asked && installing !== 'in' ? (
          <>
            <Button onClick={() => !busy && onClose()} aria-disabled={busy || undefined}>
              Not now
            </Button>
            <Button variant="primary" data-autofocus onClick={() => !busy && void install()} aria-disabled={busy || undefined}>
              {busy ? 'Installing…' : 'Install and restart'}
            </Button>
          </>
        ) : (
          <Button variant="primary" data-autofocus onClick={onClose}>
            Close
          </Button>
        )
      }
    >
      <p role="status" className="text-body">
        {busy ? 'Downloading the new version. Quoin opens again by itself when it is in.' : installing === 'in' ? 'The new version is in. Some of your writing is not saved yet, so Quoin stayed open. You get the new version the next time you open it.' : words}
      </p>
      {problem && (
        <p role="alert" className="text-sm text-danger">
          {problem}
        </p>
      )}
    </Dialog>
  );
}

/** The switch in Preferences. */
export function UpdateSettings() {
  const { backend, say } = useStore();
  const link = backend.updates;
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    link?.status().then((s) => live && setStatus(s), () => undefined);
    return () => {
      live = false;
    };
  }, [link]);
  if (!link || !status) return null;
  const fixed = status.decided === 'policy' ? 'Your organisation manages updates to Quoin.' : status.decided === 'unavailable' ? 'This copy was built from source, so it does not look for updates.' : null;
  const turn = async (enabled: boolean) => {
    setBusy(true);
    try {
      setStatus(await link.setChecks(enabled));
    } catch (e) {
      say(said(e), 'danger');
    } finally {
      setBusy(false);
    }
  };
  return (
    <section aria-labelledby="pref-updates" className="flex flex-col gap-3">
      <h3 id="pref-updates" className="font-semibold">
        Updates
      </h3>
      <p className="text-sm text-muted">
        You have Quoin {status.currentVersion}. {fixed}
      </p>
      {!fixed && (
        <label className="flex cursor-pointer items-start gap-2">
          <input type="checkbox" className="mt-0.5 size-4 accent-(--color-accent)" checked={status.enabled} aria-disabled={busy || undefined} onChange={(e) => !busy && void turn(e.target.checked)} />
          <span className="flex flex-col">
            <span className="text-sm font-medium">Look for a new version when Quoin opens</span>
            <span className="text-xs text-muted">Quoin asks GitHub which version is the newest, and says nothing about you or your documents. Nothing is installed until you say so.</span>
          </span>
        </label>
      )}
    </section>
  );
}
