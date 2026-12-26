// SPDX-License-Identifier: AGPL-3.0-or-later
//
// A toolbar that stays on one row (issue #218). As room runs out, the tools
// used least go into a More button at its end, in the order they had.

import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { Button } from '../fairfold/Button.tsx';
import { cx } from '../fairfold/cx.ts';

export interface Tool {
  id: string;
  /** The highest goes under More first. Without one it always stays, and `Infinity` is under More however wide the row is. */
  fold?: number;
  /** What it is for, a heading under More when there are many there (#299). */
  group?: string;
  node: ReactNode;
}

/** The space between two tools, `gap-1`. */
const GAP = 4;
/** This many are read at a glance, with no headings. */
const FEW = 6;
/** The More button before it has been drawn. */
const MORE = 80;

/** The ids that do not fit in `room` pixels, given how wide each tool is. */
export function folded(tools: readonly Tool[], width: (id: string) => number, room: number, more = MORE): string[] {
  // Not measured yet.
  if (room === 0) return tools.filter((t) => t.fold === Infinity).map((t) => t.id);
  let used = tools.reduce((sum, t) => sum + width(t.id) + GAP, -GAP);
  const kept = tools.some((t) => t.fold === Infinity);
  if (used <= room && !kept) return [];
  used += more + GAP;
  const out: string[] = [];
  for (const t of tools.filter((x) => x.fold !== undefined).sort((a, b) => b.fold! - a.fold!)) {
    if (used <= room && t.fold !== Infinity) break;
    out.push(t.id);
    used -= width(t.id) + GAP;
  }
  // A wide one that went leaves room for others that went before it.
  return out.reduceRight<string[]>((left, id) => {
    const wide = width(id) + GAP;
    if (tools.find((t) => t.id === id)!.fold === Infinity || used + wide > room) return [id, ...left];
    used += wide;
    return left;
  }, []);
}

export function ToolRow({ label, tools, more: name = 'More tools', bare = false }: { label: string; tools: readonly Tool[]; /** What a screen reader calls the tools under More. */ more?: string; /** Without the space and the line round it, where something else gives them. */ bare?: boolean }) {
  const row = useRef<HTMLDivElement>(null);
  const more = useRef<HTMLDivElement>(null);
  /** How wide each tool is, kept while it is under More. */
  const widths = useRef(new Map<string, number>());
  const [under, setUnder] = useState<readonly string[]>([]);
  const [open, setOpen] = useState(false);
  const [room, setRoom] = useState(0);
  const panel = useId();

  useLayoutEffect(() => {
    const el = row.current;
    if (!el) return;
    const measure = () => setRoom(el.clientWidth);
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(el);
    // The names are wider or narrower once their own font is here.
    let live = true;
    void document.fonts?.ready.then(() => live && setRoom(el.clientWidth + 0.5));
    return () => {
      live = false;
      watch.disconnect();
    };
  }, []);
  // After every drawing, since a tool may come, go or change its name.
  useLayoutEffect(() => {
    for (const el of row.current?.querySelectorAll<HTMLElement>(':scope > [data-tool]') ?? []) widths.current.set(el.dataset['tool']!, el.offsetWidth);
    const now = folded(tools, (id) => widths.current.get(id) ?? 0, room, more.current?.offsetWidth || MORE);
    if (now.join() !== under.join()) setUnder(now);
  });
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => !more.current?.contains(e.target as Node) && setOpen(false);
    // Opened with the mouse, the writing still has the keyboard.
    const escape = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
      if (more.current?.contains(document.activeElement)) more.current.querySelector('button')?.focus();
    };
    document.addEventListener('pointerdown', away);
    document.addEventListener('keydown', escape, true);
    return () => {
      document.removeEventListener('pointerdown', away);
      document.removeEventListener('keydown', escape, true);
    };
  }, [open]);

  const rest = tools.filter((t) => under.includes(t.id));
  const groups = rest.length > FEW ? [...new Set(rest.map((t) => t.group))] : [undefined];
  const inGroup = (group: string | undefined) => rest.filter((t) => groups.length === 1 || t.group === group);
  return (
    <div
      data-part="tools"
      role="toolbar"
      aria-label={label}
      // The keyboard stays where it is, in the writing, so that the next key goes there.
      onMouseDown={(e) => e.target instanceof Element && e.target.closest('button') && e.preventDefault()}
      className={bare ? undefined : 'border-b border-divider px-7 py-1.5'}
    >
      <div ref={row} className="flex items-center gap-1">
        {tools
          .filter((t) => !under.includes(t.id))
          .map((t) => (
            <span key={t.id} data-tool={t.id} className="flex shrink-0 items-center gap-1 whitespace-nowrap">
              {t.node}
            </span>
          ))}
        {rest.length > 0 && (
          <div
            ref={more}
            className="relative shrink-0"
            onBlur={(e) => e.relatedTarget && !e.currentTarget.contains(e.relatedTarget) && setOpen(false)}
          >
            <Button variant="quiet" aria-expanded={open} aria-controls={open ? panel : undefined} onClick={() => setOpen((o) => !o)}>
              More
            </Button>
            {open && (
              <div id={panel} role="group" aria-label={name} onClick={(e) => (e.target as Element).closest('button') && setOpen(false)} className="absolute top-full right-0 z-30 mt-1 flex max-h-[calc(100vh-11rem)] w-max flex-col overflow-y-auto rounded-md border border-divider bg-surface p-1 shadow-lg">
                {groups.map((group, i) => (
                  <div key={group ?? i} {...(group ? { role: 'group', 'aria-label': group } : {})} className={cx('flex flex-col', i > 0 && 'mt-1 border-t border-divider pt-1')}>
                    {group && (
                      <span aria-hidden className="px-3 pt-1 pb-0.5 text-xs font-semibold text-muted">
                        {group}
                      </span>
                    )}
                    {inGroup(group).map((t) => (
                      <span key={t.id} className="flex flex-col whitespace-nowrap [&>button]:w-full [&>button]:justify-start">
                        {t.node}
                      </span>
                    ))}
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
