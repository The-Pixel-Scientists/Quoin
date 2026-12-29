// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The guide beside the writing (issue #522): its pages, and a search over
// all of them. It needs no connection, as the pages are part of the app.

import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { cx } from '../fairfold/cx.ts';
import { Icon } from '../ui/icons.tsx';
import type { Block, Inline } from './markdown.ts';
import type { Passage } from './pages.ts';
import type { Guide, Place } from './useGuide.ts';

type Pages = typeof import('./pages.ts');
type Search = typeof import('./search.ts');

const quiet = 'inline-flex min-h-target min-w-target items-center justify-center gap-1.5 rounded-md px-1.5 text-sm text-muted hover:bg-sunken hover:text-ink';

export function GuidePanel({ guide }: { guide: Guide }) {
  const { place, go, back, search, close } = guide;
  const [read, setRead] = useState<(Pages & Search) | null>(null);
  useEffect(() => {
    let live = true;
    void Promise.all([import('./pages.ts'), import('./search.ts')]).then(([p, s]) => live && setRead({ ...p, ...s }));
    return () => {
      live = false;
    };
  }, []);

  const box = useRef<HTMLInputElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const page = read?.pages().find((p) => p.id === place.page);
  const query = place.query ?? '';
  const searching = query.trim() !== '';
  const hits = read && searching ? read.searchGuide(read.passages(), query).map((p) => ({ ...p, text: read.rest(p) })) : [];

  // The keyboard starts in the search. Once it is on a page, the page has it.
  const first = useRef(true);
  const { at, scroll } = place;
  useEffect(() => {
    if (!read) return;
    const opening = first.current;
    first.current = false;
    if (searching || (opening && !at)) {
      // Going back to a search can take the button that was pressed away.
      if (opening || document.activeElement === document.body) box.current?.focus();
      return;
    }
    const el = body.current;
    if (!el) return;
    const target = scroll === undefined && at ? [...el.querySelectorAll<HTMLElement>('[data-at]')].find((x) => x.dataset['at'] === at) : undefined;
    if (target) {
      target.focus({ preventScroll: true });
      target.scrollIntoView?.({ block: 'start' });
    } else {
      el.focus({ preventScroll: true });
      el.scrollTop = scroll ?? 0;
    }
    // Typing is not going to another page, so what is typed is left out.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [read, place.page, at, scroll, searching]);

  const to = (next: Place) => go(next, body.current?.scrollTop);
  const link = (href: string, words: ReactNode) => {
    const where = read?.follow(href, place.page);
    if (!where) return words;
    if ('outside' in where)
      // Quoin opens no browser itself, so the address is there to copy.
      return (
        <>
          {words} (<span className="break-all select-all">{where.outside.replace(/^https:\/\//, '')}</span>)
        </>
      );
    return (
      <button type="button" onClick={() => to(where)} className="cursor-pointer text-left font-medium underline underline-offset-2 hover:text-muted">
        {words}
      </button>
    );
  };

  return (
    <aside
      data-part="guide"
      aria-label="Guide"
      onKeyDown={(e) => {
        if (e.key !== 'Escape' || e.nativeEvent.isComposing) return;
        e.preventDefault();
        e.stopPropagation();
        if (searching && e.target === box.current) search('');
        else close();
      }}
      className="flex min-h-0 min-w-0 flex-col gap-2 rounded-lg border border-divider bg-surface shadow-(--shadow-raised) max-[1099px]:fixed max-[1099px]:inset-y-3 max-[1099px]:right-3 max-[1099px]:z-30 max-[1099px]:w-[min(24rem,calc(100%-1.5rem))] max-[1099px]:shadow-(--shadow-overlay) min-[1100px]:my-3 min-[1100px]:mr-3"
    >
      <div className="flex items-center gap-1 border-b border-divider px-2 py-1.5">
        <h2 className="flex-1 px-1.5 text-sm font-semibold">Guide</h2>
        {guide.before && (
          <button type="button" onClick={back} className={quiet}>
            <Icon name="chevron" className="rotate-180" />
            Back
          </button>
        )}
        {(place.page !== 'README' || searching) && (
          <button type="button" onClick={() => to({ page: 'README' })} className={quiet}>
            All pages
          </button>
        )}
        <button type="button" onClick={close} className={quiet}>
          <Icon name="close" />
          <span className="sr-only">Close the guide</span>
        </button>
      </div>
      <div className="flex items-center gap-2 border-b border-divider px-3 pb-2">
        <Icon name="search" className="text-muted" />
        <input
          ref={box}
          type="search"
          aria-label="Search the guide"
          placeholder="Search the guide"
          value={query}
          onChange={(e) => search(e.target.value)}
          onKeyDown={(e) => {
            const hit = hits[0];
            if (e.key !== 'Enter' || !hit) return;
            e.preventDefault();
            to({ page: hit.page, at: hit.at });
          }}
          className="min-h-control min-w-0 flex-1 rounded-sm bg-transparent text-sm placeholder:text-muted"
        />
      </div>
      <p role="status" className="sr-only">
        {searching && read ? (hits.length === 0 ? 'Nothing found' : `${hits.length} found`) : ''}
      </p>
      <div ref={body} tabIndex={0} role="region" aria-label={searching ? 'What the guide has on it' : (page?.title ?? 'Guide page')} className="min-h-0 flex-1 overflow-y-auto px-4 pt-1 pb-8 text-sm leading-relaxed">
        {searching ? (
          <Hits hits={hits} query={query} onChoose={(h) => to({ page: h.page, at: h.at })} />
        ) : (
          page && (
            <article className="flex flex-col gap-3 select-text">
              <h3 className="text-lg font-semibold">{page.title}</h3>
              <Blocks blocks={page.blocks} at={at} link={link} top />
            </article>
          )
        )}
      </div>
    </aside>
  );
}

function Hits({ hits, query, onChoose }: { hits: readonly Passage[]; query: string; onChoose: (hit: Passage) => void }) {
  if (hits.length === 0) return <p className="pt-2 text-muted">The guide has nothing on “{query.trim()}”. Try another word for it.</p>;
  return (
    <ul aria-label="Found in the guide" className="flex flex-col gap-1">
      {hits.map((h) => (
        <li key={`${h.page} ${h.at}`}>
          <button type="button" onClick={() => onChoose(h)} className="-mx-2 flex w-[calc(100%+1rem)] flex-col gap-0.5 rounded-md px-2 py-1.5 text-left hover:bg-sunken">
            <span className="font-medium">{h.title}</span>
            <span className="line-clamp-2 text-muted">{h.text}</span>
            <span className="text-xs text-muted">{h.heading && h.heading !== h.title && h.heading !== h.pageTitle ? `${h.pageTitle}, ${h.heading}` : h.pageTitle}</span>
          </button>
        </li>
      ))}
    </ul>
  );
}

type Link = (href: string, words: ReactNode) => ReactNode;

function Words({ words, link }: { words: readonly Inline[]; link: Link }): ReactNode {
  return words.map((w, i) => {
    if (typeof w === 'string') return w;
    const inside = <Words words={w.words} link={link} />;
    if (w.kind === 'bold') return <strong key={i}>{inside}</strong>;
    if (w.kind === 'code')
      return (
        <code key={i} className="rounded-sm bg-sunken px-1 font-mono text-[0.9em] break-words whitespace-pre-wrap">
          {inside}
        </code>
      );
    return <span key={i}>{link(w.to, inside)}</span>;
  });
}

/** `top` is for the page itself, whose passages and headings can be gone to. */
function Blocks({ blocks, at, link, top = false }: { blocks: readonly Block[]; at?: string | undefined; link: Link; top?: boolean }): ReactNode {
  /** What a search or a link leads to takes the keyboard and stands out. */
  const mark = (id: string) => (top ? { 'data-at': id, tabIndex: -1 } : {});
  const chosen = (id: string) => cx('scroll-mt-10 rounded-md outline-none', top && at === id && '-mx-2 bg-accent-soft px-2 py-1');
  return blocks.map((b, n) => {
    const id = `b${n}`;
    if (b.kind === 'heading') {
      const Heading = b.level <= 2 ? 'h4' : 'h5';
      return (
        <Heading key={n} {...mark(b.id)} className={cx('scroll-mt-2 rounded-md font-semibold outline-none', b.level <= 2 ? 'pt-2 text-base' : 'pt-1')}>
          <Words words={b.words} link={link} />
        </Heading>
      );
    }
    if (b.kind === 'paragraph')
      return (
        <p key={n} {...mark(id)} className={chosen(id)}>
          <Words words={b.words} link={link} />
        </p>
      );
    if (b.kind === 'code')
      return (
        <pre key={n} className="rounded-md bg-sunken p-2 text-xs whitespace-pre-wrap">
          {b.text}
        </pre>
      );
    if (b.kind === 'table')
      return (
        <table key={n} {...mark(id)} className={cx('border-collapse text-left', chosen(id))}>
          <thead>
            <tr>
              {b.head.map((c, i) => (
                <th key={i} scope="col" className="border-b border-edge py-1.5 pr-3 align-bottom font-semibold">
                  <Words words={c} link={link} />
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {b.rows.map((r, i) => (
              <tr key={i}>
                {r.map((c, j) => (
                  <td key={j} className="border-b border-divider py-1.5 pr-3 align-top">
                    <Words words={c} link={link} />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      );
    const List = b.numbered ? 'ol' : 'ul';
    return (
      <List key={n} {...mark(id)} className={cx('flex flex-col gap-2 pl-5', b.numbered ? 'list-decimal' : 'list-disc', top && at === id && 'rounded-md bg-accent-soft py-1')}>
        {b.items.map((item, i) => (
          <li key={i} {...mark(`${id}-${i}`)} className={cx('scroll-mt-10 rounded-md outline-none', top && at === `${id}-${i}` && 'bg-accent-soft')}>
            <div className="flex flex-col gap-2">
              <Blocks blocks={item} link={link} />
            </div>
          </li>
        ))}
      </List>
    );
  });
}
