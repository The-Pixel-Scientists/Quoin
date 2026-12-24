// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Which copy the pages show, where a document has one for each row of a
// data file. It is only there for those.

import { useEffect, useState } from 'react';

import type { ShownCopy } from '../app/useCopies.ts';
import { Button } from '../fairfold/Button.tsx';
import { Icon } from '../ui/icons.tsx';

export function CopyBar({ copies, row, show }: ShownCopy) {
  const [typed, setTyped] = useState(String(row));
  useEffect(() => setTyped(String(row)), [row]);
  const go = () => {
    const wanted = Math.min(copies.count, Math.max(1, Number.parseInt(typed, 10) || row));
    setTyped(String(wanted));
    if (wanted !== row) show(wanted);
  };
  return (
    <div role="group" aria-label="Which copy" className="flex flex-wrap items-center gap-x-1 border-b border-divider bg-surface px-4 py-1.5 text-sm text-ink">
      <Button variant="quiet" aria-label="The copy before" disabled={row <= 1} onClick={() => show(row - 1)}>
        <Icon name="chevron" className="rotate-180" />
      </Button>
      <label className="flex items-center gap-1.5">
        Copy for row
        <input
          inputMode="numeric"
          value={typed}
          onChange={(e) => setTyped(e.target.value.replace(/\D/g, ''))}
          onBlur={go}
          onKeyDown={(e) => e.key === 'Enter' && go()}
          className="w-14 rounded-md border border-divider bg-surface px-2 py-1 text-right"
        />
      </label>
      <span className="whitespace-nowrap">
        of {copies.count} in {copies.file}
      </span>
      <Button variant="quiet" aria-label="The copy after" disabled={row >= copies.count} onClick={() => show(row + 1)}>
        <Icon name="chevron" />
      </Button>
    </div>
  );
}
