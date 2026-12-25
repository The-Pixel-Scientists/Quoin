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
  /** The document's language, when it is not English. Only LanguageTool knows others. */
  language: string | null;
  say: (message: string) => void;
}

export function useGrammar({ backend, prefs, on, page, root, paragraphs, language, say }: Asked) {
  const [found, setFound] = useState<Findings>(NONE);
  const [ignored, setIgnored] = useState(0);
  /** What was answered for each paragraph, and those to ask about again; their answers stand until then. */
  const known = useRef({ key: '', seen: new Map<string, readonly GrammarFinding[]>(), again: new Set<string>() });
  /** The last look, which may still be waiting for an answer. */
  const looking = useRef({ key: '', done: Promise.resolve() });
  /** The address that did not answer, so that it is said once and not at every pause. */
  const silent = useRef<string | null>(null);
  const read = useRef(paragraphs);
  read.current = paragraphs;

  const english = prefs.spelling === 'en-US' ? 'en-US' : 'en-GB';
  const address = prefs.grammar === 'languagetool' ? prefs.languagetool : null;
  const asking = on && prefs.grammar !== 'off' && backend.grammar !== undefined && (language === null || address !== null);
  const key = JSON.stringify([root, english, prefs.grammar, address, language]);

  useEffect(() => {
    if (!asking || !page) {
      setFound(NONE);
      return;
    }
    let live = true;
    const look = async (before: Promise<void>) => {
      if (known.current.key !== key) known.current = { key, seen: new Map(), again: new Set() };
      const { seen, again } = known.current;
      const here = read.current();
      const show = () => setFound(new Map(here.flatMap((p) => (seen.get(p)?.length ? [[p, seen.get(p)!] as const] : []))));
      show();
      // LanguageTool can take a minute to start. What it is reading is not sent again.
      await before;
      if (!live) return;
      const fresh = here.filter((p) => !seen.has(p) || again.has(p));
      try {
        for (let at = 0; at < fresh.length && live; at += AT_ONCE) {
          const some = fresh.slice(at, at + AT_ONCE);
          const answers = await backend.grammar!.check(english, some, address, language);
          some.forEach((p, n) => {
            seen.set(p, answers[n] ?? []);
            again.delete(p);
          });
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
    const timer = setTimeout(() => {
      // Another way of checking does not wait for the one before.
      const before = looking.current.key === key ? looking.current.done : Promise.resolve();
      looking.current = { key, done: look(before) };
    }, GRAMMAR_PAUSE_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [asking, page, key, ignored, english, address, language, backend, say]);

  const ignore = useCallback(
    async (paragraph: string, finding: GrammarFinding) => {
      await backend.grammar?.ignore(paragraph, finding);
      // The same words may stand elsewhere, which the shell can tell.
      const { seen, again } = known.current;
      for (const [p, all] of seen) if (all.some((f) => f.rule === finding.rule)) again.add(p);
      seen.set(paragraph, (seen.get(paragraph) ?? []).filter((f) => f !== finding));
      setIgnored((n) => n + 1);
    },
    [backend],
  );
  return { found, ignore, on: asking };
}
