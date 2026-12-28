// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The document's pictures as the writing view shows them (#169). The shell
// reads each file, inside the document's folder only, and the page holds it
// as a blob for an <img>, which runs no script an SVG may carry.

import type { Node as PMNode } from 'prosemirror-model';
import type { NodeView } from 'prosemirror-view';
import { useEffect, useMemo, useRef, useState } from 'react';

import type { Backend } from '../../app/backend.ts';
import type { EditorView, Stands } from './model.ts';
import { cardActions, picturesIn } from './model.ts';
import { looksTheSame } from './stay.ts';

/** A picture to show, or why there is none. */
export type Look = { url: string } | { problem: string };
export type Looks = ReadonlyMap<string, Look>;

export const NO_LOOKS: Looks = new Map();

/** The kinds a web view draws. A PDF, which Typst also places, keeps its name. */
const KINDS: Record<string, string> = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', svg: 'image/svg+xml' };

export const kindOf = (path: string): string | undefined => KINDS[/\.([a-z0-9]+)$/i.exec(path)?.[1]?.toLowerCase() ?? ''];

/** What of a picture is to change: its file is another one after `crop`, `turn` and `replace`. */
export type PictureChange = 'alt' | 'size' | 'crop' | 'turn' | 'replace' | 'caption';

/** The kinds that are made of dots, which can be cropped (issue #410) and turned (issue #496). */
export const canCrop = (path: string) => !['image/svg+xml', undefined].includes(kindOf(path));

const release = (look: Look | undefined) => {
  if (look && 'url' in look) URL.revokeObjectURL(look.url);
};

/**
 * The pictures `view` places, by the path each is written with. A file is
 * read once, and again when something in the folder changes; the last ones
 * stay up until the new ones arrive, so nothing blinks.
 */
export function usePictures(backend: Backend | null, file: string | null, view: EditorView | undefined, diskChanges: number): Looks {
  const [looks, setLooks] = useState(NO_LOOKS);
  const held = useRef<Looks>(NO_LOOKS);
  const readFor = useRef('');
  const read = backend?.picture;
  const key = useMemo(() => JSON.stringify(read && view ? [...new Set(picturesIn(view).map((p) => p.path).filter(kindOf))] : []), [read, view]);
  useEffect(() => {
    const wanted = JSON.parse(key) as string[];
    if (!read || !file) return;
    const now = JSON.stringify([file, diskChanges]);
    const fresh = readFor.current === now;
    const missing = fresh ? wanted.filter((p) => !held.current.has(p)) : wanted;
    if (missing.length === 0) return;
    let live = true;
    const one = async (path: string): Promise<[string, Look]> => {
      try {
        return [path, { url: URL.createObjectURL(new Blob([await read(file, path)], { type: kindOf(path) ?? '' })) }];
      } catch (e) {
        return [path, { problem: e instanceof Error ? e.message : String(e) }];
      }
    };
    void Promise.all(missing.map(one)).then((got) => {
      if (!live) return got.forEach(([, look]) => release(look));
      readFor.current = now;
      const next = new Map(fresh ? held.current : []);
      for (const [path, look] of got) next.set(path, look);
      const old = held.current;
      held.current = next;
      setLooks(next);
      for (const [path, look] of old) if (next.get(path) !== look) release(look);
    });
    return () => {
      live = false;
    };
  }, [read, file, key, diskChanges]);
  useEffect(
    () => () => {
      held.current.forEach(release);
      held.current = NO_LOOKS;
      readFor.current = '';
    },
    [],
  );
  return looks;
}

/** The longer side of a copied picture, in dots. More only slows the program it is pasted in. */
const WIDEST = 2000;

/**
 * The picture's place in the writing: the picture, then what it shows, in
 * words.
 */
export class PictureView implements NodeView {
  readonly dom = document.createElement('div');
  private readonly shown = document.createElement('div');
  /** As wide as the picture is, with a handle at each lower corner to pull (issue #462). */
  private readonly frame = document.createElement('span');
  private readonly corners = (['left', 'right'] as const).map((side) => {
    const corner = document.createElement('span');
    corner.className = 'q-picture-corner';
    corner.dataset['side'] = side;
    return corner;
  });
  private readonly name = document.createElement('span');
  /** What stands under one among words. Any other has a caption to write in. */
  private readonly caption = document.createElement('span');
  private readonly alt = document.createElement('span');
  private readonly action = document.createElement('button');
  private readonly size = document.createElement('button');
  private readonly crop = document.createElement('button');
  private readonly turn = document.createElement('button');
  private readonly replace = document.createElement('button');
  private readonly buttons = [this.action, this.size, this.crop, this.turn, this.replace];
  /** What else there is to do with it and the pictures next to it. */
  private row: HTMLButtonElement[] = [];
  private image: HTMLImageElement | null = null;
  node: PMNode;
  private readonly look: (path: string) => Look | undefined;

  constructor(node: PMNode, look: (path: string) => Look | undefined) {
    this.node = node;
    this.look = look;
    this.dom.className = node.type.name !== 'shot' ? 'q-picture' : node.attrs['within'] ? 'q-picture q-shot q-shot-within' : 'q-picture q-shot';
    this.caption.className = 'q-shot-caption';
    this.dom.setAttribute('contenteditable', 'false');
    this.shown.className = 'q-picture-shown';
    this.frame.className = 'q-picture-frame';
    this.shown.append(this.frame);
    this.shown.hidden = true;
    this.name.className = 'q-picture-file';
    for (const [button, does] of [
      [this.action, 'alt'],
      [this.size, 'size'],
      [this.crop, 'crop'],
      [this.turn, 'turn'],
      [this.replace, 'replace'],
    ] as const) {
      button.type = 'button';
      button.className = 'q-picture-action';
      button.dataset['action'] = does;
    }
    this.place();
    this.size.textContent = 'Size';
    this.crop.textContent = 'Crop';
    this.turn.textContent = 'Turn';
    this.replace.textContent = 'Replace';
    this.dom.append(this.shown, this.name, this.caption, this.alt, ...this.buttons);
    this.draw();
  }

  /** Tells the buttons where in the source the picture is. */
  private place() {
    for (const button of [...this.buttons, ...this.row]) {
      button.dataset['from'] = String(this.node.attrs['from']);
      button.dataset['to'] = String(this.node.attrs['to']);
    }
  }

  /** Typing above it only moves it, so the picture stays up (issue #238). */
  update(next: PMNode): boolean {
    if (next.type !== this.node.type || next.attrs['within'] !== this.node.attrs['within']) return false;
    const same = looksTheSame(this.node, next);
    this.node = next;
    this.place();
    if (!same) this.draw();
    return true;
  }

  /** Draws it again, as when its file has been read. */
  draw() {
    const { path, alt, width, stands } = this.node.attrs as { path: string; alt: string | null; width: string | null; stands: Stands };
    const look = this.look(path);
    if (look && 'url' in look) {
      if (this.image?.src !== look.url) {
        const image = document.createElement('img');
        image.draggable = false;
        // Typing above it puts it up again, which must not blink.
        image.decoding = 'sync';
        // A file that is no picture after all: its name says which one.
        image.onerror = () => {
          this.shown.hidden = true;
          this.name.hidden = false;
        };
        image.src = look.url;
        this.frame.replaceChildren(image, ...this.corners);
        this.shown.hidden = false;
        this.name.hidden = true;
        this.image = image;
      }
      // As on the pages, where a share is of the width of the text.
      const sized = width !== null && /^[\d.]+(%|cm|mm|in|pt)$/.test(width);
      this.frame.style.width = sized ? width : '';
      this.frame.toggleAttribute('data-sized', sized);
      this.shown.dataset['stands'] = stands;
      this.image.alt = alt ?? '';
      this.image.title = path.split('/').pop() ?? path;
    } else {
      this.image = null;
      this.shown.hidden = true;
      this.frame.replaceChildren();
      this.name.hidden = false;
    }
    const problem = look && 'problem' in look ? look.problem : null;
    this.name.textContent = problem ?? path;
    this.name.classList.toggle('q-picture-missing', problem !== null);
    if (alt) {
      const tag = document.createElement('span');
      tag.className = 'q-picture-tag';
      tag.textContent = 'Alt text';
      this.alt.replaceChildren(tag, ` ${alt}`);
    } else this.alt.textContent = (this.node.attrs['of'] as number) > 1 ? 'No alt text.' : 'No alt text. Readers who cannot see the picture get nothing.';
    this.alt.className = alt ? 'q-picture-alt' : 'q-picture-alt q-picture-missing';
    const words = this.node.attrs['caption'] as string | null | undefined;
    this.caption.textContent = words ?? '';
    this.caption.hidden = !words;
    this.action.textContent = alt ? 'Change alt text' : 'Add alt text';
    // One beside others is as wide as they leave it, and one on the line is
    // too small to have a handle in the way.
    this.size.hidden = (this.node.attrs['of'] as number) > 1;
    for (const corner of this.corners) corner.hidden = this.size.hidden || Boolean(this.node.attrs['within']) || corner.dataset['side'] === stands;
    this.crop.hidden = this.turn.hidden = this.image === null || !canCrop(path);
    for (const button of this.row) button.remove();
    this.row = cardActions(this.node).map(([does, words]) => {
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'q-picture-action';
      button.dataset['action'] = does;
      button.textContent = words;
      return button;
    });
    this.dom.append(...this.row);
    this.place();
    // Someone going from button to button hears which picture each is for.
    for (const button of [...this.buttons, ...this.row]) button.setAttribute('aria-label', `${button.textContent}: ${path}`);
  }

  /** The picture as it is shown, to go on the clipboard. */
  asData(): string | null {
    const { image } = this;
    if (!image?.complete || !image.naturalWidth) return null;
    const scale = Math.min(1, WIDEST / Math.max(image.naturalWidth, image.naturalHeight));
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(image.naturalWidth * scale);
    canvas.height = Math.round(image.naturalHeight * scale);
    try {
      canvas.getContext('2d')?.drawImage(image, 0, 0, canvas.width, canvas.height);
      return canvas.toDataURL('image/png');
    } catch {
      // Some web views will not hand over a drawing made from an SVG.
      return null;
    }
  }

  ignoreMutation() {
    return true;
  }
}
