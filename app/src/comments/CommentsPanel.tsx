// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The Comments panel (issue #28): the threads on the file being edited, in
// the order their text comes. Each shows the words it is on (a button that
// selects them), its messages, a reply box, and Resolve or Reopen. Resolved
// threads are folded away until asked for. A thread whose words have gone
// from the file stays, marked as detached, until someone deletes it.

import { useRef, useState } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';
import { keysOf } from '../shell/shortcuts.ts';
import type { CommentThread } from './comments.ts';
import type { Comments, PlacedThread } from './useComments.ts';

const when = (iso: string) => {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? '' : d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
};

const short = (s: string) => (s.length > 80 ? `${s.slice(0, 77)}…` : s);

function Thread({ placed, comments, onShow }: { placed: PlacedThread; comments: Comments; onShow: (from: number, to: number) => void }) {
  const { thread, at, words } = placed;
  const [answer, setAnswer] = useState('');
  const sending = useRef(false);
  // One that came from a Word file may have been on no words here.
  const label = words ? `Comment on “${short(words)}”` : 'Comment on no words';
  return (
    <li aria-label={label} className={cx('flex flex-col gap-2 rounded-md border border-divider bg-surface p-3', thread.resolved && 'opacity-80')}>
      {at ? (
        <button type="button" onClick={() => onShow(at.from, at.to)} className="text-left text-sm text-muted italic underline-offset-2 hover:underline" title="Select this text">
          “{short(words)}”
        </button>
      ) : !thread.quote ? (
        <p className="text-sm text-muted">The words this was on are not in the document.</p>
      ) : (
        <p className="text-sm text-muted">
          <span className="italic">“{short(thread.quote)}”</span> is no longer in this file.
        </p>
      )}
      <ol className="flex flex-col gap-2">
        {thread.messages.map((m, i) => (
          <li key={i} className="text-sm">
            <p className="flex flex-wrap items-baseline gap-x-2">
              <span className="font-semibold">{m.author || 'Someone'}</span>
              <span className="text-xs text-muted">{when(m.at)}</span>
            </p>
            <p className="whitespace-pre-wrap">{m.text}</p>
          </li>
        ))}
      </ol>
      {!thread.resolved && (
        <form
          className="flex flex-col gap-1.5"
          onSubmit={(e) => {
            e.preventDefault();
            if (sending.current) return;
            sending.current = true;
            // It stays in the box until it is saved.
            void comments
              .reply(thread.id, answer)
              .then((saved) => saved && setAnswer((now) => (now === answer ? '' : now)))
              .finally(() => (sending.current = false));
          }}
        >
          <textarea
            aria-label={`Reply to ${label.charAt(0).toLowerCase()}${label.slice(1)}`}
            rows={2}
            value={answer}
            onChange={(e) => setAnswer(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
                e.preventDefault();
                e.currentTarget.form?.requestSubmit();
              }
            }}
            placeholder="Reply"
            className="rounded-md border border-divider bg-surface px-2 py-1.5 text-sm"
          />
          {answer.trim() && (
            <Button type="submit" className="self-start">
              Reply
            </Button>
          )}
        </form>
      )}
      <div className="flex flex-wrap gap-1.5">
        <Button variant="quiet" onClick={() => comments.setResolved(thread.id, !thread.resolved)}>
          {thread.resolved ? 'Reopen' : 'Resolve'}
        </Button>
        <Button variant="quiet" onClick={() => comments.remove(thread.id)}>
          Delete
        </Button>
      </div>
    </li>
  );
}

export function CommentsPanel({ comments, onShow, nameOf, onOpen, onClose }: { comments: Comments; /** Puts the panel away. */ onClose?: (() => void) | undefined; onShow: (from: number, to: number) => void; /** What a file is called. */ nameOf: (file: string) => string; /** Goes to a thread in another file. */ onOpen: (thread: CommentThread) => void }) {
  const [showResolved, setShowResolved] = useState(false);
  const open = comments.placed.filter((p) => !p.thread.resolved);
  const resolved = comments.placed.filter((p) => p.thread.resolved);
  return (
    <section aria-label="Comments" className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3">
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-sm font-semibold">Comments</h2>
        {onClose && (
          <Button variant="quiet" onClick={onClose} aria-label="Close the comments">
            Close
          </Button>
        )}
      </div>
      {open.length === 0 && <p className="text-sm text-muted">{comments.elsewhere.length > 0 ? 'No open comments here.' : 'No open comments.'} Select some text and choose Comment, or press {keysOf('comment').join('+')}.</p>}
      <ul aria-label="Open comments" className="flex flex-col gap-2">
        {open.map((p) => (
          <Thread key={p.thread.id} placed={p} comments={comments} onShow={onShow} />
        ))}
      </ul>
      {comments.elsewhere.length > 0 && (
        <>
          <h3 className="text-sm font-semibold">In the rest of the document</h3>
          <ul aria-label="Comments in other files" className="flex flex-col gap-2">
            {comments.elsewhere.map((t) => (
              <li key={t.id}>
                <button type="button" onClick={() => onOpen(t)} className="flex w-full flex-col gap-1 rounded-md border border-divider bg-surface p-3 text-left text-sm hover:border-edge">
                  <span className="text-xs text-muted">{nameOf(t.file)}</span>
                  <span className="text-muted italic">“{short(t.quote)}”</span>
                  <span>
                    <span className="font-semibold">{t.messages[0]?.author || 'Someone'}</span> {short(t.messages[0]?.text ?? '')}
                    {t.messages.length > 1 && <span className="text-muted"> and {t.messages.length === 2 ? '1 reply' : `${t.messages.length - 1} replies`}</span>}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      {resolved.length > 0 && (
        <>
          <Button variant="quiet" className="self-start" aria-expanded={showResolved} onClick={() => setShowResolved((s) => !s)}>
            {showResolved ? 'Hide' : 'Show'} {resolved.length === 1 ? '1 resolved comment' : `${resolved.length} resolved comments`}
          </Button>
          {showResolved && (
            <ul aria-label="Resolved comments" className="flex flex-col gap-2">
              {resolved.map((p) => (
                <Thread key={p.thread.id} placed={p} comments={comments} onShow={onShow} />
              ))}
            </ul>
          )}
        </>
      )}
    </section>
  );
}
