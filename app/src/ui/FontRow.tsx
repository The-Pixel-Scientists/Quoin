// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Choosing a font: who else has it is said beside each (issues #32, #275).

import { useId } from 'react';

import type { FontFamily } from '../app/backend.ts';
import { cx } from '../fairfold/cx.ts';

const field = 'min-h-control rounded-md border border-divider bg-surface px-2 text-sm text-ink';

export function FontRow({ label, value, fonts, none, strong = false, onChange }: { label: string; value: string; fonts: readonly FontFamily[]; /** What no font of its own comes to, where that is a choice. */ none?: string; strong?: boolean; onChange: (font: string) => void }) {
  const id = useId();
  const chosen = fonts.find((f) => f.name.toLowerCase() === value.toLowerCase());
  const groups = [
    ['quoin', 'Come with Quoin'],
    ['document', 'In this document'],
    ['computer', 'On this computer'],
  ] as const;
  const note = fonts.length === 0 || (none !== undefined && value === '') ? null : !chosen ? 'Not on this computer, so another font stands in for it.' : chosen.from === 'computer' ? 'Only on this computer. Put its files in the document’s fonts folder to take it along.' : null;
  return (
    <div className="flex flex-col gap-1">
      <label htmlFor={id} className={cx('text-sm', strong && 'font-semibold')}>
        {label}
      </label>
      <select id={id} value={chosen?.name ?? value} onChange={(e) => onChange(e.target.value)} aria-describedby={note ? `${id}-note` : undefined} className={cx(field, 'w-full', strong && 'font-semibold')}>
        {none !== undefined && <option value="">{none}</option>}
        {!chosen && value !== '' && <option value={value}>{value}</option>}
        {groups.map(([from, name]) => {
          const some = fonts.filter((f) => f.from === from);
          return (
            some.length > 0 && (
              <optgroup key={from} label={name}>
                {some.map((f) => (
                  <option key={f.name} value={f.name}>
                    {f.name}
                  </option>
                ))}
              </optgroup>
            )
          );
        })}
      </select>
      {note && (
        <p id={`${id}-note`} className="text-xs text-muted">
          {note}
        </p>
      )}
    </div>
  );
}
