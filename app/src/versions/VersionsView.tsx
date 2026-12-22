// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The document's versions (issue #29), shown in a side panel in Expert and
// in a dialog in Basic. The words are a writer's: a version is saved, and
// the document can go back to one. Git is named only where it matters, to
// someone whose document is already part of a git repository.

import { useEffect, useId, useRef, useState } from 'react';

import { useStore } from '../app/store.tsx';
import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { Dialog } from '../fairfold/dialog/Dialog.tsx';
import { CompareView } from './CompareView.tsx';
import { PublishSection } from './PublishSection.tsx';
import type { VersionsState } from './useVersions.ts';
import { filesOf, sizeOf, when } from './versions.ts';
import type { Change, Version } from './versions.ts';

const field = 'min-h-control w-full rounded-md border border-divider bg-surface px-2.5 text-sm font-normal';

const DID: Record<Change['kind'], string> = { added: 'new', changed: 'changed', removed: 'removed' };

/** The name on versions, asked for only when neither git nor Preferences has one. */
function useAuthor(gitAuthor: string | null) {
  const { prefs, setPrefs } = useStore();
  const [name, setName] = useState('');
  const known = gitAuthor ?? prefs.author.trim();
  return {
    ask: !known,
    name,
    setName,
    take: () => {
      if (known) return known;
      if (name.trim()) setPrefs({ author: name.trim() });
      return name.trim();
    },
  };
}

function AuthorField({ author }: { author: ReturnType<typeof useAuthor> }) {
  if (!author.ask) return null;
  return (
    <label className="flex flex-col gap-1.5 text-sm font-semibold">
      <span>
        Your name <span className="font-normal text-muted">(shown on your versions and comments)</span>
      </span>
      <input value={author.name} maxLength={80} autoComplete="name" onChange={(e) => author.setName(e.target.value)} className={field} />
    </label>
  );
}

function Begin({ state }: { state: VersionsState }) {
  const { doc } = useStore();
  const status = state.status;
  const author = useAuthor(status?.gitAuthor ?? null);
  if (status?.kept !== 'no') return null;
  return (
    <form
      className="flex flex-col gap-3"
      onSubmit={(e) => {
        e.preventDefault();
        void state.start('First version', author.take());
      }}
    >
      <p className="text-sm">A version is a copy of the whole document at one moment, with a note on what changed. You can look back through them and go back to any one.</p>
      {status.refusal ? (
        <p className="text-sm text-muted">{status.refusal}</p>
      ) : (
        <>
          <p className="text-sm text-muted">
            Versions stay on this computer, in the document’s folder. They take in everything in {doc?.name}: {filesOf(status.folder.files)}, {sizeOf(status.folder.bytes)}.
          </p>
          <AuthorField author={author} />
          <Button type="submit" variant="primary" className="self-start" disabled={state.busy}>
            Save the first version
          </Button>
        </>
      )}
    </form>
  );
}

function SaveForm({ state, asked }: { state: VersionsState; asked: number }) {
  const { unsaved } = useStore();
  const status = state.status;
  const author = useAuthor(status?.gitAuthor ?? null);
  const [note, setNote] = useState('');
  const box = useId();
  // Save version in the menu puts the cursor here, once the box is drawn:
  // the first time, the versions are still being read when it is chosen.
  const drawn = status?.kept === 'yes';
  const answered = useRef(0);
  useEffect(() => {
    if (!drawn || asked === answered.current) return;
    answered.current = asked;
    document.getElementById(box)?.focus();
  }, [asked, box, drawn]);
  if (status?.kept !== 'yes') return null;
  // Text not yet saved to disk is saved with the version, so it counts too.
  const changes = [...status.changes, ...unsaved.filter((f) => !status.changes.some((c) => c.path === f)).map((path): Change => ({ path, kind: 'changed' }))];
  return (
    <form
      className="flex flex-col gap-3"
      onSubmit={(e) => {
        e.preventDefault();
        void state.saveVersion(note, author.take()).then((ok) => ok && setNote(''));
      }}
    >
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        <span>
          What changed <span className="font-normal text-muted">(optional)</span>
        </span>
        <input id={box} value={note} maxLength={200} onChange={(e) => setNote(e.target.value)} className={field} />
      </label>
      <AuthorField author={author} />
      <Button type="submit" variant="primary" className="self-start" disabled={state.busy || changes.length === 0}>
        Save version
      </Button>
      {changes.length === 0 ? (
        <p className="text-sm text-muted">Nothing has changed since the last version.</p>
      ) : (
        <details className="text-sm text-muted">
          <summary className="cursor-pointer">{changes.length === 1 ? '1 file has changed since the last version' : `${filesOf(changes.length)} have changed since the last version`}</summary>
          <ul className="mt-1 flex flex-col gap-0.5 pl-4">
            {changes.slice(0, 50).map((c) => (
              <li key={c.path} className="break-all">
                {c.path} <span className="text-xs">({DID[c.kind]})</span>
              </li>
            ))}
            {changes.length > 50 && <li>and {changes.length - 50} more</li>}
          </ul>
        </details>
      )}
      <label className="flex items-start gap-2 text-sm">
        <input type="checkbox" className="mt-0.5" checked={status.onSave} onChange={(e) => state.setOnSave(e.target.checked)} />
        Save a version every time I save this document
      </label>
    </form>
  );
}

/** The versions, newest first, with what to do with each. */
function List({ state, onRestore, onCompare }: { state: VersionsState; onRestore: (v: Version) => void; onCompare: (v: Version) => void }) {
  const { backend, prefs, unsaved } = useStore();
  // Going back to the latest version only means something once there are changes to drop.
  const changed = unsaved.length > 0 || (state.status?.kept === 'yes' && state.status.changes.length > 0);
  const expert = prefs.mode === 'expert';
  return (
    <>
      <ol aria-label="Saved versions" className="flex flex-col">
        {state.versions.map((v, i) => (
          <li key={v.id} className={cx('flex flex-col gap-0.5 py-2.5', i > 0 && 'border-t border-divider')}>
            <p className="text-sm font-semibold break-words">{v.note || 'No note'}</p>
            <p className="text-xs text-muted">
              {when(v.at)}, {v.author || 'Someone'}
              {expert && <span className="font-mono"> {v.id.slice(0, 7)}</span>}
            </p>
            {i === 0 && <p className="text-xs text-muted">Latest version</p>}
            {(i > 0 || changed) && (
              <div className="-ml-control-x flex flex-wrap gap-1.5">
                {backend.comparing && (
                  <Button variant="quiet" onClick={() => onCompare(v)} aria-label={`What changed since ${v.note || 'this version'}, ${when(v.at)}`}>
                    What changed since
                  </Button>
                )}
                <Button variant="quiet" onClick={() => onRestore(v)} disabled={state.busy} aria-label={`Go back to ${v.note || 'this version'}, ${when(v.at)}`}>
                  Go back to this
                </Button>
              </div>
            )}
          </li>
        ))}
      </ol>
      {state.more && (
        <Button variant="quiet" className="self-start" onClick={state.showOlder}>
          Show older versions
        </Button>
      )}
    </>
  );
}

/** `asked` goes up each time the person chooses Save version from a menu. */
export function VersionsView({ state, asked }: { state: VersionsState; asked: number }) {
  const { doc } = useStore();
  const [backTo, setBackTo] = useState<Version | null>(null);
  const [compare, setCompare] = useState<Version | null>(null);
  const { status } = state;
  return (
    <div className="flex flex-col gap-4">
      {state.problem && (
        <p role="alert" className="text-sm text-danger">
          {state.problem}
        </p>
      )}
      {!status && !state.problem && <p className="text-sm text-muted">Reading the versions…</p>}
      <Begin state={state} />
      <SaveForm state={state} asked={asked} />
      {status?.kept === 'yes' && status.largerFolder && <p className="text-sm text-muted">This document is part of the git repository in {status.largerFolder}. Versions saved here are commits on its current branch and hold this document’s files only.</p>}
      {status?.kept === 'yes' && state.publishing && <PublishSection key={doc?.root} publishing={state.publishing} larger={status.largerFolder !== null} withEmail={status.gitAuthor !== null} />}
      {status?.kept === 'yes' && <List state={state} onRestore={setBackTo} onCompare={setCompare} />}
      {compare && <CompareView from={compare} versions={state.versions} onClose={() => setCompare(null)} />}
      <Dialog
        open={backTo !== null}
        onOpenChange={(o) => !o && setBackTo(null)}
        title="Go back to this version?"
        description={
          backTo && (
            <>
              The document goes back to “{backTo.note}”, saved {when(backTo.at)}. If anything has changed since the last version, Quoin saves that as a version first, so you can return to it.
            </>
          )
        }
        actions={
          <>
            <Button onClick={() => setBackTo(null)}>Cancel</Button>
            <Button
              variant="primary"
              data-autofocus
              onClick={() => {
                if (backTo) void state.restore(backTo);
                setBackTo(null);
              }}
            >
              Go back to this version
            </Button>
          </>
        }
      />
    </div>
  );
}

export function VersionsPanel({ state, asked }: { state: VersionsState; asked: number }) {
  return (
    <section aria-label="Versions" className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3">
      <h2 className="text-sm font-semibold">Versions</h2>
      <VersionsView state={state} asked={asked} />
    </section>
  );
}

export function VersionsDialog({ open, onClose, state, asked }: { open: boolean; onClose: () => void; state: VersionsState; asked: number }) {
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Versions" wide actions={<Button onClick={onClose}>Close</Button>}>
      <VersionsView state={state} asked={asked} />
    </Dialog>
  );
}
