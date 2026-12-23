// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Arranging frames (issue #34): which frame is chosen, where it is about to
// be, and the edits that put it there. Each drag, typed value or run of
// arrow keys is one edit in the shell, so one undo. The frames themselves
// come from the compiler with the pages, so they are always where Typst
// drew them.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import type { Backend, FramePicture, PlacedFrame } from '../app/backend.ts';
import type { Page } from '../app/store.tsx';
import type { Edit, EditorView } from '../editor/visual/model.ts';
import type { Arranged, ArrangeActions } from './ArrangeLayer.tsx';
import type { LayerStep } from './FrameBar.tsx';
import { sameBox, usualMargins } from './geometry.ts';
import type { Box, PageGrid } from './geometry.ts';
import { LOOK_FILE, USUAL_GRID, readGrid } from './look.ts';
import type { Grid } from './look.ts';

/** Arrow keys pressed closer together than this are one move, in milliseconds. */
export const NUDGE_PAUSE_MS = 400;

const SNAP_KEY = 'quoin.snap';

/** The start of a frame's words, from its source. */
export function frameWords(source: string): string {
  const body = source.slice(source.indexOf('[') + 1).replace(/\]\s*$/, '');
  const picture = /^\s*#image\(\s*"([^"]*)"/.exec(body);
  if (picture) return `picture ${picture[1]!.split('/').pop()}`;
  const words = body
    // An escaped character is itself; markup and calls are left out.
    .replace(/\\(.)|#[\w.-]+(?:\([^)]*\))?|[*_=[\]]/g, (_, escaped?: string) => escaped ?? ' ')
    .replace(/\s+/g, ' ')
    .trim();
  if (words === '') return 'empty';
  return words.length > 32 ? `${words.slice(0, 31).trimEnd()}…` : words;
}

/** What changes in how a frame is drawn. A fill of `none`, or a border with no width, takes it away. */
export type LookChange = Omit<Extract<Edit, { op: 'setFrameLook' }>, 'op' | 'from' | 'to'>;

export interface Arranging {
  available: boolean;
  on: boolean;
  setOn: (on: boolean) => void;
  snap: boolean;
  setSnap: (on: boolean) => void;
  /** Every frame of the file being edited, and those of other files, which cannot be moved from here. */
  items: { page: number; item: Arranged }[];
  chosen: Arranged | null;
  layers: { under: number; over: number };
  /** The frame the chosen one's text runs on into, and those it could (issue #39). */
  next: number | null;
  nexts: { index: number; label: string }[];
  /** How many frames hold more text than fits. */
  overs: number;
  busy: boolean;
  gridOf: (page: number) => PageGrid;
  actions: ArrangeActions;
  add: () => void;
  layer: (step: LayerStep) => void;
  /** Changes how the chosen frame is drawn (issue #189). */
  dress: (look: LookChange) => void;
  /** Puts a picture in the chosen frame. */
  fill: (picture: FramePicture) => void;
  runOn: (index: number | null) => void;
  unlink: () => void;
}

export function useArrange({ backend, textOf, file, text, pages, frames, stale, expert, docRoot, files, diskChanges, onView, onWrite, say }: {
  backend: Backend;
  /** A file's text with unsaved changes, so the grid follows the template editor (issue #32). */
  textOf: (file: string) => Promise<string>;
  file: string | null;
  text: string;
  pages: Page[];
  frames: PlacedFrame[];
  stale: boolean;
  expert: boolean;
  docRoot: string | null;
  files: readonly string[];
  diskChanges: number;
  onView: (view: EditorView) => void;
  /** Opens a file at a source offset, to write there. */
  onWrite: (file: string, offset: number) => void;
  say: (text: string) => void;
}): Arranging {
  const available = expert && backend.visual && backend.putFrame !== undefined;
  const [wanted, setOn] = useState(false);
  const on = available && wanted;
  const [snap, setSnapState] = useState(() => localStorage.getItem(SNAP_KEY) !== 'off');
  const setSnap = useCallback((next: boolean) => {
    localStorage.setItem(SNAP_KEY, next ? 'on' : 'off');
    setSnapState(next);
  }, []);
  const [chosen, setChosen] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  /** Where a frame was put, shown until the pages with it there arrive. */
  const [moving, setMoving] = useState<{ index: number; box: Box } | null>(null);
  /** The call to choose once the next pages arrive, after an edit moved it in the source. */
  const follow = useRef<number | null>(null);
  const focusNext = useRef(false);
  const nudging = useRef<ReturnType<typeof setTimeout> | null>(null);

  const [grid, setGrid] = useState<Grid>(USUAL_GRID);
  const hasLook = files.includes(LOOK_FILE);
  useEffect(() => {
    let live = true;
    if (!on || !docRoot || !hasLook) {
      setGrid(USUAL_GRID);
      return;
    }
    textOf(LOOK_FILE).then(
      (toml) => {
        if (!live) return;
        const next = readGrid(toml);
        setGrid((g) => (g.columns === next.columns && g.rows === next.rows && g.gutter === next.gutter ? g : next));
      },
      () => live && setGrid(USUAL_GRID),
    );
    return () => {
      live = false;
    };
    // New pages may be drawn from a changed look.
  }, [on, textOf, docRoot, hasLook, diskChanges, pages]);

  // New pages: the frames are where the compiler says, and the chosen one
  // is found again by its call, or by its order when the text moved it.
  const count = useRef(frames.length);
  useEffect(() => {
    const call = follow.current;
    follow.current = null;
    setMoving(null);
    if (call !== null) {
      const index = frames.findIndex((f) => f.file === file && f.from === call);
      setChosen(index < 0 ? null : index);
      if (index >= 0 && focusNext.current) requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-frame="${index}"]`)?.focus());
      focusNext.current = false;
    } else if (frames.length !== count.current) setChosen(null);
    count.current = frames.length;
  }, [frames, file]);

  useEffect(() => {
    setChosen(null);
    setMoving(null);
  }, [docRoot, on]);

  const words = useMemo(() => {
    const bytes = new TextEncoder().encode(text);
    const read = new TextDecoder();
    return frames.map((f) => (f.file === file ? frameWords(read.decode(bytes.slice(f.from, f.to))) : `in ${f.file}`));
  }, [frames, text, file]);

  const items = useMemo(
    () =>
      frames.map((f, index) => {
        const here = f.file === file && !stale;
        const box = moving?.index === index ? moving.box : { x: f.x, y: f.y, width: f.width, height: f.height, rotate: Math.round(f.rotate * 10) / 10 || 0 };
        const story = f.link ? mates(frames, f) : [];
        const chain = story.length > 1 ? { at: story.indexOf(index) + 1, of: story.length } : null;
        const said = words[index] ?? 'empty';
        return { page: f.page, item: { index, frame: here ? f : { ...f, movable: false }, box, words: chain && said === 'empty' ? 'text from another frame' : said, chain } };
      }),
    [frames, file, stale, moving, words],
  );
  const chosenItem = chosen === null ? null : (items[chosen] ?? null);

  const gridOf = useCallback(
    (page: number): PageGrid => {
      const p = pages[page];
      const width = p?.width ?? 595;
      const height = p?.height ?? 842;
      // Every frame says what its page is like; a page without one is most
      // likely like its neighbours.
      const like = frames.find((f) => f.page === page) ?? frames[0];
      return { width, height, margins: like?.margins ?? usualMargins(width, height), line: like?.line ?? 0, sure: like !== undefined, ...grid };
    },
    [pages, frames, grid],
  );

  const chosenNow = useRef(chosen);
  chosenNow.current = chosen;
  /** Runs one change in the shell and shows its answer. The frame it changed stays chosen, unless `of` was and another is by now. */
  const run = useCallback(
    async (change: () => Promise<EditorView>, of?: number) => {
      if (!file) return;
      setBusy(true);
      try {
        // The shell may not have this file open for editing yet, as when
        // the Typst view is showing. Asking again for text it has is free.
        await backend.editorView(file, text);
        const view = await change();
        follow.current = of === undefined || chosenNow.current === of ? (view.frame?.[0] ?? null) : null;
        onView(view);
      } catch (e) {
        setMoving(null);
        say(e instanceof Error ? e.message : String(e));
      } finally {
        setBusy(false);
      }
    },
    [backend, file, text, onView, say],
  );
  const edit = useCallback((e: Edit, of?: number) => run(() => backend.editorEdit(file ?? '', e), of), [run, backend, file]);

  const place = useCallback(
    (index: number, box: Box) => {
      const f = frames[index];
      if (!f) return;
      if (sameBox(f, box)) {
        setMoving(null);
        return;
      }
      setMoving({ index, box });
      // Only what changed is sent, so only that is written.
      const change = Object.fromEntries((['x', 'y', 'width', 'height', 'rotate'] as const).filter((k) => Math.abs(f[k] - box[k]) >= 0.01).map((k) => [k, box[k]]));
      void edit({ op: 'setFrame', from: f.from, to: f.to, ...change }, index);
    },
    [frames, edit],
  );

  const latest = useRef({ moving, place });
  latest.current = { moving, place };
  /** Sends a run of arrow keys now rather than after the pause. */
  const settle = useCallback(() => {
    if (nudging.current === null) return;
    clearTimeout(nudging.current);
    nudging.current = null;
    const { moving: m, place: put } = latest.current;
    if (m) put(m.index, m.box);
  }, []);
  useEffect(() => () => void (nudging.current !== null && clearTimeout(nudging.current)), []);

  const actions = useMemo<ArrangeActions>(
    () => ({
      choose: (index) => {
        settle();
        setChosen(index);
      },
      place: (index, box) => {
        if (nudging.current !== null) clearTimeout(nudging.current);
        nudging.current = null;
        place(index, box);
      },
      nudge: (index, dx, dy) => {
        setMoving((m) => {
          const f = frames[index]!;
          const from = m?.index === index ? m.box : { x: f.x, y: f.y, width: f.width, height: f.height, rotate: f.rotate };
          return { index, box: { ...from, x: from.x + dx, y: from.y + dy } };
        });
        if (nudging.current !== null) clearTimeout(nudging.current);
        nudging.current = setTimeout(settle, NUDGE_PAUSE_MS);
      },
      send: (index, page, box) => {
        const f = frames[index];
        if (!f || !file) return;
        focusNext.current = true;
        void run(() => backend.putFrame!(file, { page, x: box.x, y: box.y, width: box.width, height: box.height }, [f.from, f.to]));
      },
      draw: (page, box) => {
        if (!file) return;
        focusNext.current = true;
        void run(() => backend.putFrame!(file, { page, x: box.x, y: box.y, width: box.width, height: box.height }, null));
      },
      remove: (index) => {
        const f = frames[index];
        if (f) void edit({ op: 'deleteFrame', from: f.from, to: f.to });
      },
      write: (index) => {
        settle();
        // A linked frame's words may be written in another one of its chain.
        const holds = (i: number) => words[i] !== 'empty';
        const from = !holds(index) && frames[index]?.link ? (mates(frames, frames[index]).find(holds) ?? index) : index;
        const f = frames[from];
        // An empty frame's words start inside its bracket.
        if (f) onWrite(f.file, f.file === file && !holds(from) ? f.to - 1 : f.offset);
      },
      undo: (redo) => {
        settle();
        void edit({ op: redo ? 'redo' : 'undo' });
      },
    }),
    [frames, file, words, backend, run, edit, place, settle, onWrite],
  );

  const add = useCallback(() => {
    const page = pageInView();
    const g = gridOf(page);
    const across = g.width - g.margins.left - g.margins.right;
    // Half the text's width, a fifth of the page down, clear of any frame
    // already in that spot.
    const box = { x: g.margins.left, y: g.margins.top + g.height / 5, width: across / 2, height: g.height / 6, rotate: 0 };
    while (frames.some((f) => f.page === page && Math.abs(f.x - box.x) < 4 && Math.abs(f.y - box.y) < 4) && box.y < g.height / 2) {
      box.x += 14;
      box.y += 14;
    }
    actions.draw(page, box);
  }, [actions, frames, gridOf]);

  const samePage = chosenItem ? items.filter((i) => i.page === chosenItem.page && i.item.frame.file === file) : [];
  const at = chosenItem ? samePage.indexOf(chosenItem) : -1;
  const layer = (step: LayerStep) => {
    if (!chosenItem) return;
    const f = chosenItem.item.frame;
    void edit({ op: 'layerFrame', from: f.from, to: f.to, page: samePage.map((i) => [i.item.frame.from, i.item.frame.to]), layer: step });
  };

  const dress = (look: LookChange) => {
    if (!chosenItem) return;
    const { index, frame } = chosenItem.item;
    void edit({ op: 'setFrameLook', from: frame.from, to: frame.to, ...look }, index);
  };
  const fill = (picture: FramePicture) => {
    if (!chosenItem) return;
    const { from, to } = chosenItem.item.frame;
    focusNext.current = true;
    void edit({ op: 'fillFrame', from, to, ...picture });
  };

  const story = chosenItem?.item.chain ? mates(frames, chosenItem.item.frame) : [];
  const next = chosenItem ? (story[story.indexOf(chosenItem.item.index) + 1] ?? null) : null;
  // Text fills frames in the order of the pages, so it can run on to any
  // frame on the same page, and to those on later pages that come before
  // where it goes now.
  const nexts = items
    .filter(({ page, item }) => chosenItem && item.frame.movable && item !== chosenItem.item && (item.index === next || (!item.frame.link && (page === chosenItem.page || (page > chosenItem.page && (next === null || item.index < next))))))
    .map(({ page, item }) => {
      const order = items.filter((i) => i.page === page && i.item.index <= item.index).length;
      return { index: item.index, label: `Frame ${order}${page === chosenItem?.page ? '' : ` on page ${page + 1}`}, ${item.words}` };
    });
  const callOf = (i: number): [number, number] => [frames[i]!.from, frames[i]!.to];
  const runOn = (index: number | null) => {
    if (!chosenItem || index === next) return;
    const [from, to] = callOf(chosenItem.item.index);
    if (index === null) void edit({ op: 'unlinkFrame', from, to, rest: true });
    else void edit({ op: 'linkFrame', from, to, into: callOf(index), page: samePage.map((i) => callOf(i.item.index)) });
  };
  const unlink = () => {
    if (!chosenItem) return;
    const [from, to] = callOf(chosenItem.item.index);
    void edit({ op: 'unlinkFrame', from, to, rest: false });
  };
  // Frames of one chain keep their order, so none is over or under another.
  const passes = (i: { item: Arranged }) => !story.includes(i.item.index);

  return {
    available,
    on,
    setOn,
    snap,
    setSnap,
    items,
    chosen: chosenItem?.item ?? null,
    layers: { under: samePage.slice(0, Math.max(0, at)).filter(passes).length, over: at < 0 ? 0 : samePage.slice(at + 1).filter(passes).length },
    next,
    nexts,
    overs: items.filter((i) => i.item.frame.over).length,
    busy,
    gridOf,
    actions,
    add,
    layer,
    dress,
    fill,
    runOn,
    unlink,
  };
}

/** The frames that share a story with `frame`, in the order its text fills them. */
function mates(frames: PlacedFrame[], frame: PlacedFrame): number[] {
  return frames.flatMap((f, i) => (f.link === frame.link && f.file === frame.file ? [i] : []));
}

/** The page most in view, from 0. */
function pageInView(): number {
  let best = 0;
  let most = 0;
  for (const el of document.querySelectorAll<HTMLElement>('.quoin-page[data-page]')) {
    const pane = el.closest('ol')?.getBoundingClientRect();
    const box = el.getBoundingClientRect();
    if (!pane) continue;
    const seen = Math.min(box.bottom, pane.bottom) - Math.max(box.top, pane.top);
    if (seen > most) {
      most = seen;
      best = Number(el.dataset['page']);
    }
  }
  return best;
}
