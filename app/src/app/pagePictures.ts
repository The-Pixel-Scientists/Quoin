// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The pictures on the pages. The shell sends each once, and its drawings of
// the pages only name them: a page with a photograph would otherwise be
// several megabytes for every letter typed on it. Here each is a blob the
// drawings point to, let go of when no page has it any more.

/** A picture as the shell sends it. */
export interface PagePicture {
  name: string;
  /** All of it, as a `data:` address in base64. */
  data: string;
}

const STAND_IN = /quoin-picture:([0-9a-f]{32})/g;

function blobOf(data: string): Blob {
  const comma = data.indexOf(',');
  const bytes = Uint8Array.from(atob(data.slice(comma + 1)), (c) => c.charCodeAt(0));
  return new Blob([bytes], { type: data.slice('data:'.length, data.indexOf(';')) });
}

export class PagePictures {
  private readonly held = new Map<string, string>();
  /** The names of the pictures on each page, by its hash. */
  private readonly on = new Map<string, string[]>();

  /** The names of those held, which the shell need not send again. */
  names(): string[] {
    return [...this.held.keys()];
  }

  add(pictures: readonly PagePicture[]) {
    for (const p of pictures) if (!this.held.has(p.name)) this.held.set(p.name, URL.createObjectURL(blobOf(p.data)));
  }

  /** The drawing of the page with this hash, showing its pictures. */
  drawn(hash: string, svg: string): string {
    const names: string[] = [];
    const shows = svg.replace(STAND_IN, (all, name: string) => {
      names.push(name);
      return this.held.get(name) ?? all;
    });
    if (names.length > 0) this.on.set(hash, names);
    return shows;
  }

  /** Lets go of what none of the pages with these hashes shows. */
  keepOnly(hashes: { has(hash: string): boolean }) {
    for (const hash of this.on.keys()) if (!hashes.has(hash)) this.on.delete(hash);
    const shown = new Set([...this.on.values()].flat());
    for (const [name, url] of this.held) {
      if (shown.has(name)) continue;
      URL.revokeObjectURL(url);
      this.held.delete(name);
    }
  }
}
