// SPDX-License-Identifier: AGPL-3.0-or-later
//
// How a numbered list counts (issue #257): 1, 2, 3, or letters, or Roman
// numerals. In the source it is a `#set enum(numbering: ...)` before the list.

import { inPattern } from './model.ts';

const FORMS = ['1.', '1)', '(1)', 'a.', 'a)', '(a)', 'A.', 'i.', 'i)', '(i)', 'I.'];

/** The first three numbers of a list that counts as `form`. */
const three = (form: string) => [1, 2, 3].map((n) => inPattern(form, 0, n)).join(' ');

export function ListTools({ form, choose }: { /** How it counts now, such as `(a)`. */ form: string; choose: (form: string) => void }) {
  return (
    <select aria-label="How the list counts" title="How the list counts. Brackets and full stops are the same at every level." className="rounded-md border border-divider bg-surface px-2 py-1 text-sm" value={form} onChange={(e) => choose(e.target.value)}>
      {/* Said where the choice is made (#268): Typst has one pair of brackets for all the levels. */}
      <optgroup label="Brackets go for every level of the list">
        {(FORMS.includes(form) ? FORMS : [form, ...FORMS]).map((f) => (
          <option key={f} value={f}>
            {three(f)}
          </option>
        ))}
      </optgroup>
    </select>
  );
}
