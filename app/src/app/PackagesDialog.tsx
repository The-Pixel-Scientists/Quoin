// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Asks before fetching the packages a document needs from Typst Universe
// (issue #190). It names each one, and nothing is fetched without a yes.

import { useEffect, useRef, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import type { Backend } from './backend.ts';

export function PackagesDialog({ first, packages, onCame, onSome, onFailed, onClose }: {
  /** The package Typst stopped at, or null while there is nothing to ask. */
  first: string | null;
  packages: NonNullable<Backend['packages']>;
  /** What came: the packages asked for, and those they needed. */
  onCame: (names: string[]) => void;
  /** Some may have come, though not all. */
  onSome: () => void;
  /** Why they did not come, when the question was closed meanwhile and cannot say it. */
  onFailed: (why: string) => void;
  onClose: () => void;
}) {
  const [needed, setNeeded] = useState<string[]>([]);
  const [fetching, setFetching] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  /** Which question this is, so that an answer to a closed one does nothing here. */
  const asked = useRef(0);
  useEffect(() => {
    const now = ++asked.current;
    setRefused(null);
    setFetching(false);
    setNeeded(first ? [first] : []);
    if (first === null) return;
    packages.needed(first).then(
      (names) => now === asked.current && names.length > 0 && setNeeded(names),
      () => {},
    );
  }, [first, packages]);
  const fetchThem = async () => {
    const now = asked.current;
    setRefused(null);
    setFetching(true);
    try {
      const names = await packages.fetch(needed);
      onCame(names);
      if (now === asked.current) onClose();
    } catch (e) {
      const why = e instanceof Error ? e.message : String(e);
      onSome();
      if (now !== asked.current) return onFailed(why);
      setRefused(why);
      const left = first && (await packages.needed(first).catch(() => null));
      if (left && left.length > 0 && now === asked.current) setNeeded(left);
    } finally {
      if (now === asked.current) setFetching(false);
    }
  };
  const one = needed.length === 1;
  return (
    <Dialog
      open={first !== null}
      onOpenChange={(open) => !open && onClose()}
      title={one ? 'Get a package from Typst Universe?' : 'Get packages from Typst Universe?'}
      description={one ? 'The document uses this package, which is not on this computer:' : 'The document uses these packages, which are not on this computer:'}
      actions={
        <>
          <Button onClick={onClose}>{fetching ? 'Close' : 'Cancel'}</Button>
          <Button variant="primary" onClick={() => void fetchThem()} disabled={fetching}>
            {one ? 'Get package' : 'Get packages'}
          </Button>
        </>
      }
    >
      <ul className="flex max-h-60 flex-col gap-1 overflow-y-auto">
        {needed.map((name) => (
          <li key={name} className="font-mono text-sm">
            {name}
          </li>
        ))}
      </ul>
      <p className="text-sm text-muted">Quoin fetches {one ? 'it' : 'them'} from packages.typst.org, with anything {one ? 'it needs' : 'they need'} in turn, and tells that site nothing about the document. Packages are written by other people. They are kept in Typst’s own folder, where other Typst programs find them too.</p>
      <p role="status" className="text-sm">
        {fetching ? 'Fetching…' : ''}
      </p>
      {refused && (
        <p role="alert" className="text-sm text-danger">
          {refused}
        </p>
      )}
    </Dialog>
  );
}
