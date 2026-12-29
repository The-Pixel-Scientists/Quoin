// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The accessibility check (issue #188): what would stop somebody using the
// finished document, in the order it is read, each with a way to put it
// right. It is drawn anew with the pages, so it keeps up with the writing.

import { fixLabel, countFindings, sayFinding } from '../app/findings.ts';
import type { Finding } from '../app/backend.ts';
import { Button } from '../fairfold/Button.tsx';

interface Props {
  /** Null while there are no pages to look at. */
  findings: Finding[] | null;
  onFix: (finding: Finding) => void;
  /** Puts every equation in words that has none, where Quoin can (issue #570). */
  onSayEquations?: (() => void) | undefined;
  onClose?: (() => void) | undefined;
}

export function CheckPanel({ findings, onFix, onSayEquations, onClose }: Props) {
  const equations = findings?.filter((f) => f.kind === 'equationAlt' && f.file).length ?? 0;
  return (
    <section aria-labelledby="check-heading" className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center justify-between gap-2 px-4 pt-3 pb-1.5">
        <h2 id="check-heading" className="text-xs font-semibold tracking-wide text-muted uppercase">
          Accessibility check
        </h2>
        {onClose && (
          <Button variant="quiet" onClick={onClose}>
            Close
          </Button>
        )}
      </div>
      <p role="status" className="px-4 pb-2 text-sm text-muted">
        {findings === null
          ? 'This starts once the pages can be drawn.'
          : findings.length === 0
            ? 'Nothing to put right. This looks for what can be told by rule, so read the alt text and link words through yourself too.'
            : `${countFindings(findings.length)} to put right for people who use a screen reader or move by headings.`}
      </p>
      {onSayEquations && equations > 1 && (
        <div className="flex flex-col items-start gap-1 px-4 pb-3 text-sm">
          <Button onClick={onSayEquations}>Put all {equations} equations in words</Button>
          <p className="text-muted">Quoin works them out from the symbols. Read them through: you know what yours mean.</p>
        </div>
      )}
      {findings !== null && findings.length > 0 && (
        <ul className="flex min-h-0 flex-col gap-2 overflow-y-auto px-4 pb-4">
          {findings.map((f, i) => {
            const { what, why } = sayFinding(f);
            const fix = fixLabel(f);
            const where = [f.page === undefined ? null : `Page ${f.page + 1}`, f.words ? `“${f.words}”` : null].filter(Boolean).join(', ');
            return (
              <li key={i} className="flex flex-col gap-1 rounded-md border border-divider bg-surface p-3 text-sm">
                <p className="font-semibold">{what}</p>
                {where && <p className="break-words text-muted">{where}</p>}
                <p>{why}</p>
                {fix ? (
                  <button type="button" aria-label={where ? `${fix}: ${where}` : fix} onClick={() => onFix(f)} className="self-start rounded-sm py-0.5 text-accent underline underline-offset-2">
                    {fix}
                  </button>
                ) : (
                  <p className="text-muted">This comes from a Typst package, so it cannot be changed here.</p>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
