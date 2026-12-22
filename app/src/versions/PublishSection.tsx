// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Publishing, below the form that saves a version (issue #29). It takes one
// line until the person has set somewhere to publish to.

import { useId, useState } from 'react';
import type { FormEvent } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { SettleDialog } from './SettleDialog.tsx';
import type { Publishing } from './usePublishing.ts';
import { isWeb, versionsOf } from './publishing.ts';
import type { Destination } from './publishing.ts';

const field = 'min-h-control w-full rounded-md border border-divider bg-surface px-2.5 text-sm font-normal';

export function TokenField({ value, onChange, again, opening = false }: { value: string; onChange: (v: string) => void; again: boolean; opening?: boolean }) {
  const help = useId();
  return (
    <div className="flex flex-col gap-1.5">
      <label className="flex flex-col gap-1.5 text-sm font-semibold">
        <span>Access token{opening && <span className="font-normal text-muted"> (if it is private)</span>}</span>
        <input type="password" value={value} autoComplete="off" spellCheck={false} aria-describedby={help} onChange={(e) => onChange(e.target.value)} className={field} />
      </label>
      <p id={help} className="text-xs text-muted">
        Make one in your account settings on that website, and let it read and write this repository. It is kept in this computer’s keychain, not in the document.
        {again && ' Leave this empty to use the one you gave before.'}
      </p>
    </div>
  );
}

/** What publishing gives away, for the person to read before it does. */
function WhatIsSent({ larger, withEmail }: { larger: boolean; withEmail: boolean }) {
  return (
    <p className="text-sm">
      {larger
        ? 'This document is part of a larger git repository. Publishing sends the whole of its current branch, other files included.'
        : `Publishing sends every version, with its note and the name${withEmail ? ' and email address git put' : ''} on it. Anyone who can open the repository can read them all, along with anything you have since taken out.`}
    </p>
  );
}

function Setup({ publishing, larger, withEmail, onDone, onCancel }: { publishing: Publishing; larger: boolean; withEmail: boolean; onDone: () => void; onCancel: () => void }) {
  const old = publishing.destination ?? null;
  const [address, setAddress] = useState(old?.address ?? '');
  const [token, setToken] = useState('');
  const help = useId();
  const submit = (e: FormEvent) => {
    e.preventDefault();
    void publishing.publishTo(address, token).then((taken) => taken && onDone());
  };
  return (
    <form className="flex flex-col gap-3" onSubmit={submit}>
      <div className="flex flex-col gap-1.5">
        <label className="flex flex-col gap-1.5 text-sm font-semibold">
          Address
          <input value={address} autoComplete="off" spellCheck={false} autoCapitalize="none" autoFocus aria-describedby={help} onChange={(e) => setAddress(e.target.value)} className={field} />
        </label>
        <p id={help} className="text-xs text-muted">
          Make an empty repository on a git website, such as GitHub, GitLab or Codeberg, and paste its address here. An empty shared folder works too.
        </p>
      </div>
      {isWeb(address) && <TokenField value={token} onChange={setToken} again={old !== null && old.address === address.trim()} />}
      <WhatIsSent larger={larger} withEmail={withEmail} />
      <Problem publishing={publishing} />
      <div className="flex flex-wrap gap-2">
        <Button type="submit" variant="primary" disabled={publishing.doing !== null || !address.trim()}>
          Publish
        </Button>
        <Button onClick={onCancel}>Cancel</Button>
        {old?.kind === 'web' && (
          <Button variant="quiet" onClick={publishing.forgetToken}>
            Remove the token from this computer
          </Button>
        )}
      </div>
    </form>
  );
}

function Problem({ publishing }: { publishing: Publishing }) {
  if (!publishing.problem) return null;
  return (
    <p role="alert" className="text-sm break-words text-danger">
      {publishing.problem.message}
    </p>
  );
}

const waiting = (d: Destination) => (d.waiting === null ? 'Nothing has been published there from this computer yet.' : d.waiting === 0 ? 'Every version is published.' : `${versionsOf(d.waiting)} to publish.`);

function Published({ publishing, destination, larger, withEmail, onChange }: { publishing: Publishing; destination: Destination; larger: boolean; withEmail: boolean; onChange: () => void }) {
  const [token, setToken] = useState('');
  const needsToken = publishing.problem?.why === 'token' && destination.kind === 'web';
  const busy = publishing.doing !== null;
  const { clashes } = publishing;
  const [settling, setSettling] = useState(false);
  return (
    <form
      className="flex flex-col gap-3"
      onSubmit={(e) => {
        e.preventDefault();
        void (needsToken && token.trim() ? publishing.publishTo(destination.address, token) : publishing.publish());
        setToken('');
      }}
    >
      <p className="text-sm">
        <span className="break-all">{destination.address}</span>
        <span className="block text-muted">{waiting(destination)}</span>
      </p>
      {/* A folder that came with an address never went through the form above. */}
      {(larger || destination.waiting === null) && <WhatIsSent larger={larger} withEmail={withEmail} />}
      <Problem publishing={publishing} />
      {clashes && (
        <>
          <Button variant="primary" className="self-start" disabled={busy} onClick={() => setSettling(true)}>
            Choose what to keep
          </Button>
          <SettleDialog
            key={`${clashes.yours} ${clashes.theirs}`}
            clashes={clashes}
            open={settling}
            busy={busy}
            onClose={() => setSettling(false)}
            onSettle={(settled) => {
              setSettling(false);
              void publishing.settle(settled);
            }}
          />
        </>
      )}
      {needsToken && <TokenField value={token} onChange={setToken} again={false} />}
      <div className="flex flex-wrap gap-2">
        <Button type="submit" disabled={busy}>
          Publish
        </Button>
        {!larger && (
          <Button onClick={() => void publishing.bringIn()} disabled={busy}>
            Bring in new versions
          </Button>
        )}
        <Button variant="quiet" onClick={onChange} disabled={busy}>
          Change address
        </Button>
      </div>
    </form>
  );
}

/** `withEmail` when git is set up here, since it then puts an email address on each version. */
export function PublishSection({ publishing, larger, withEmail }: { publishing: Publishing; larger: boolean; withEmail: boolean }) {
  const [editing, setEditing] = useState(false);
  const title = useId();
  const { destination } = publishing;
  if (destination === undefined) return null;
  const change = (on: boolean) => {
    publishing.dismiss();
    setEditing(on);
  };
  return (
    <section aria-labelledby={title} className="flex flex-col gap-2 border-t border-divider pt-4">
      <h3 id={title} className="text-sm font-semibold">
        Publish
      </h3>
      {editing ? (
        <Setup publishing={publishing} larger={larger} withEmail={withEmail} onDone={() => setEditing(false)} onCancel={() => change(false)} />
      ) : destination ? (
        <Published publishing={publishing} destination={destination} larger={larger} withEmail={withEmail} onChange={() => change(true)} />
      ) : (
        <>
          <p className="text-sm text-muted">Send your versions to a git website or a shared folder, as a copy to fall back on or to work on with other people.</p>
          <Problem publishing={publishing} />
          <Button className="self-start" onClick={() => change(true)}>
            Set up publishing
          </Button>
        </>
      )}
      <p role="status" className="text-sm text-muted">
        {publishing.doing ?? publishing.done}
      </p>
    </section>
  );
}
