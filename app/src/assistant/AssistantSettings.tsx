// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Connecting an assistant the person runs themselves, over MCP (issue #50;
// docs/INTERFACE-PRINCIPLES.md, principle 9). Quoin has no AI of its own.
// The connection is off until the person turns it on, after being told
// plainly that the company behind the assistant may see what it reads. A
// second switch lets it change documents too, one undoable step at a time.

import { useEffect, useState } from 'react';

import { useStore } from '../app/store.tsx';
import type { AssistantStatus } from '../app/backend.ts';
import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';

/** Each tool in the words of someone reading over its shoulder. */
const DID: Record<string, string> = {
  list_documents: 'Listed the open documents',
  read_outline: 'Read an outline',
  list_slots: 'Listed the template’s slots',
  read_text: 'Read text',
  read_source: 'Read Typst source',
  check_document: 'Checked for problems',
  page_images: 'Looked at pages',
  read_pdf: 'Took a PDF',
  replace_text: 'Change some words',
  insert_block: 'Add a block',
  delete_block: 'Take out a block',
};

const when = (at: number) => new Date(at).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });

export function AssistantSettings() {
  const { backend, say } = useStore();
  const link = backend.assistant;
  const [status, setStatus] = useState<AssistantStatus | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!link) return;
    let live = true;
    let stop: (() => void) | undefined;
    const look = () => void link.status().then((s) => live && setStatus(s), () => undefined);
    look();
    void link.onCalled(look).then(
      (s) => {
        if (live) stop = s;
        else s();
      },
      () => undefined,
    );
    return () => {
      live = false;
      stop?.();
    };
  }, [link]);

  if (!link || !status) return null;
  const config = JSON.stringify(status.config, null, 2);

  async function turn(change: { enabled?: boolean; changes?: boolean }) {
    setBusy(true);
    try {
      setStatus(await link!.set(change));
    } catch (e) {
      say(e instanceof Error ? e.message : String(e), 'danger');
    } finally {
      setBusy(false);
    }
  }

  return (
    <section aria-labelledby="pref-assistant" className="flex flex-col gap-3">
      <h3 id="pref-assistant" className="font-semibold">
        AI assistant
      </h3>
      <p className="text-sm text-muted">
        Quoin has no AI built in. If you use an assistant that can connect to other apps (over the Model Context Protocol), you can let it read the documents you have open and see their pages.
      </p>
      <div className="rounded-md border border-warning/40 bg-warning-soft p-3 text-sm">
        <p className="font-medium">Before you turn this on</p>
        <p className="text-muted">Whatever the assistant reads goes to the company that runs it, under their terms. Leave it off for documents that must stay on this computer.</p>
      </div>
      <label className="flex cursor-pointer items-start gap-2">
        <input type="checkbox" className="mt-0.5 size-4 accent-(--color-accent)" checked={status.enabled} disabled={busy} onChange={(e) => void turn({ enabled: e.target.checked })} />
        <span className="flex flex-col">
          <span className="text-sm font-medium">Let an assistant connect to Quoin</span>
          <span className="text-xs text-muted">Off unless you turn it on. Turning it off stops the connection at once.</span>
        </span>
      </label>
      <label className={cx('flex items-start gap-2', status.enabled ? 'cursor-pointer' : 'opacity-60')}>
        <input
          type="checkbox"
          className="mt-0.5 size-4 accent-(--color-accent)"
          checked={status.changes}
          disabled={busy || !status.enabled}
          aria-describedby="pref-assistant-changes"
          onChange={(e) => void turn({ changes: e.target.checked })}
        />
        <span className="flex flex-col">
          <span className="text-sm font-medium">Let it change documents too</span>
          <span id="pref-assistant-changes" className="text-xs text-muted">
            {status.enabled ? 'It can change words, and add or take out paragraphs, headings and list items. You see each change as it is made, Undo takes it back, and nothing is saved until you save.' : 'Turn on the connection first.'}
          </span>
        </span>
      </label>
      {status.enabled && (
        <div className="flex flex-col gap-2">
          <div className="flex items-center justify-between gap-3">
            <p className="text-sm font-medium">Paste this into your assistant’s settings</p>
            <Button
              variant="quiet"
              onClick={() =>
                void navigator.clipboard.writeText(config).then(
                  () => say('Copied the connection settings.', 'success'),
                  () => say('The settings could not be copied. Select them and copy instead.', 'danger'),
                )
              }
            >
              Copy
            </Button>
          </div>
          <pre className="max-h-48 overflow-auto rounded-md bg-sunken p-3 text-xs" tabIndex={0} role="region" aria-label="Connection settings">
            {config}
          </pre>
          <details className="text-sm">
            <summary className="cursor-pointer font-medium">What the assistant has asked for{status.calls.length ? ` (${status.calls.length})` : ''}</summary>
            {status.calls.length === 0 ? (
              <p className="mt-1 text-muted">Nothing since Quoin opened.</p>
            ) : (
              <ul className="mt-1 flex max-h-48 flex-col gap-1 overflow-y-auto">
                {status.calls.map((c, i) => (
                  <li key={`${c.at}-${i}`} className="flex gap-3 text-xs">
                    <span className="shrink-0 text-muted">{when(c.at)}</span>
                    <span className="font-medium">{DID[c.tool] ?? c.tool}</span>
                    <span className="text-muted">{c.outcome}</span>
                  </li>
                ))}
              </ul>
            )}
          </details>
        </div>
      )}
    </section>
  );
}
