// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Whose versions and comments these are, asked for once where it is needed.

import { useState } from 'react';

import { useStore } from '../app/store.tsx';

const field = 'min-h-control w-full rounded-md border border-divider bg-surface px-2.5 text-sm font-normal';

/** The name on versions and comments, asked for only when neither git nor Preferences has one. */
export function useAuthor(gitAuthor: string | null) {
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

export function AuthorField({ author }: { author: ReturnType<typeof useAuthor> }) {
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
