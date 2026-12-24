// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The grammar check of the page as it is written (issue #288). A paragraph is
// asked about once, a moment after the typing stops, and what was found is
// kept by its words, so only what changes is looked at again.

import { useCallback, useEffect, useRef, useState } from 'react';

import type { Backend, GrammarFinding } from './backend.ts';
import type { Prefs } from './prefs.ts';

export type Findings = ReadonlyMap<string, readonly GrammarFinding[]>;

const NONE: Findings = new Map();

/** How long the typing has to stop for. */
export const GRAMMAR_PAUSE_MS = 700;

/** The most paragraphs sent at once, so that the first underlines of a long document come soon. */
const AT_ONCE = 200;

interface Asked {
  backend: Backend;
  prefs: Prefs;
  /** Whether the page is there to be read. */
  on: boolean;
  /** Changes when the page does. */
  page: unknown;
  /** The document: what is ignored belongs to it. */
  root: string | undefined;
  paragraphs: () => string[];
  say: (message: string) => void;
}

export function useGrammar({ backend, prefs, on, page, root, paragraphs, say }: Asked) {
  const [found, setFound] = useState<Findings>(NONE);
  const [ignored, setIgnored] = useState(0);
  const known = useRef<{ key: string; seen: Map<string, readonly GrammarFinding[]> }>({ key: '', seen: new Map() });
  /** The address that did not answer, so that it is said once and not at every pause. */
  const silent = useRef<string | null>(null);
  const read = useRef(paragraphs);
  read.current = paragraphs;

  const english = prefs.spelling === 'en-US' ? 'en-US' : 'en-GB';
  const address = prefs.grammar === 'languagetool' ? prefs.languagetool : null;
  const asking = on && prefs.grammar !== 'off' && backend.grammar !== undefined;
  const key = JSON.stringify([root, english, prefs.grammar, address, ignored]);

  useEffect(() => {
    if (!asking || !page) {
      setFound(NONE);
      return;
    }
    let live = true;
    const look = async () => {
      if (known.current.key !== key) known.current = { key, seen: new Map() };
      const { seen } = known.current;
      const here = read.current();
      const show = () => setFound(new Map(here.flatMap((p) => (seen.get(p)?.length ? [[p, seen.get(p)!] as const] : []))));
      show();
      const fresh = here.filter((p) => !seen.has(p));
      try {
        for (let at = 0; at < fresh.length && live; at += AT_ONCE) {
          const some = fresh.slice(at, at + AT_ONCE);
          const answers = await backend.grammar!.check(english, some, address);
          some.forEach((p, n) => seen.set(p, answers[n] ?? []));
          if (live) show();
        }
        silent.current = null;
      } catch (e) {
        if (!live || silent.current === key) return;
        silent.current = key;
        say(e instanceof Error ? e.message : String(e));
      }
      // Paragraphs that are gone need not be remembered for ever.
      if (live && seen.size > here.length + 2_000) known.current.seen = new Map(here.flatMap((p) => (seen.has(p) ? [[p, seen.get(p)!] as const] : [])));
    };
    const timer = setTimeout(() => void look(), GRAMMAR_PAUSE_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [asking, page, key, english, address, backend, say]);

  const ignore = useCallback(
    async (paragraph: string, finding: GrammarFinding) => {
      await backend.grammar?.ignore(paragraph, finding);
      setIgnored((n) => n + 1);
    },
    [backend],
  );
  return { found, ignore, on: asking };
}
