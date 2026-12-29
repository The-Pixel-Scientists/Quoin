// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The pictures in what was copied from Word (issue #555). Its HTML only says
// where on the computer each one is, and a page may not look there. The same
// copy as RTF has them whole, one after another in the same order.

export interface RtfPicture {
  /** Null for a drawing in one of Windows' own formats, which Quoin does not read. */
  type: 'image/png' | 'image/jpeg' | null;
  /** As two digits for each byte, perhaps with line ends among them. */
  digits: string;
  /** How wide it is on the page, in pixels as HTML counts them, or 0. */
  width: number;
  /** It is cropped, turned or recoloured on the page, and here as it was before. */
  changed: boolean;
}

/** What Word says beside a picture that is not on the page as it is in its file. */
const CHANGED = /\\piccrop[lrtb]-?[1-9]|\\sn (?:rotation|fFlip[HV]|pictureGray|pictureBiLevel)\}\{\\sv (?!0\})/;

/** What is not in the text: a second copy of each picture for old programs, the edges of the page, and pictures used as bullets. */
const ELSEWHERE = /^(nonshppict|header[lrf]?|footer[lrf]?|listpicture|info|background)$/;

interface Group {
  /** Nothing in it counts. */
  out: boolean;
  /** The picture whose group this is. */
  picture: { type: RtfPicture['type']; digits: string[]; goal: number; scale: number; from: number } | null;
}

/** Each picture in some RTF, from the first. */
export function rtfPictures(rtf: string): RtfPicture[] {
  const found: RtfPicture[] = [];
  const groups: Group[] = [{ out: false, picture: null }];
  const sign = /[{}]|\\(?:([a-z]+)(-?\d+)? ?|[^a-z])/g;
  let from = 0;
  for (let m = sign.exec(rtf); m; m = sign.exec(rtf)) {
    const group = groups.at(-1)!;
    if (group.picture && m.index > from) group.picture.digits.push(rtf.slice(from, m.index));
    const [all, word, number] = m;
    if (all === '{') groups.push({ out: group.out, picture: null });
    else if (all === '}') {
      if (group.picture) {
        const { type, digits, goal, scale, from: start } = group.picture;
        found.push({ type, digits: digits.join(''), width: (goal * scale) / 1500, changed: CHANGED.test(rtf.slice(start, Math.min(start + 5000, m.index))) });
      }
      if (groups.length > 1) groups.pop();
    } else if (word === 'bin') sign.lastIndex += Math.max(0, Number(number ?? 0));
    else if (word === 'pict' && !group.out) group.picture = { type: null, digits: [], goal: 0, scale: 100, from: m.index };
    else if (word && ELSEWHERE.test(word)) group.out = true;
    else if (group.picture) {
      if (word === 'pngblip') group.picture.type = 'image/png';
      else if (word === 'jpegblip') group.picture.type = 'image/jpeg';
      else if (word === 'picwgoal') group.picture.goal = Number(number);
      else if (word === 'picscalex') group.picture.scale = Number(number);
    }
    from = sign.lastIndex;
  }
  return found;
}

/** The bytes that `digits` stand for. */
export function bytesOf(digits: string): Uint8Array<ArrayBuffer> {
  const clean = digits.replace(/[^\da-f]/gi, '');
  const bytes = new Uint8Array(clean.length >> 1);
  for (let i = 0; i < bytes.length; i++) bytes[i] = parseInt(clean.slice(2 * i, 2 * i + 2), 16);
  return bytes;
}

/** Whether a picture is as wide as the HTML says that one is. */
export const isAsWide = (picture: RtfPicture, width: number) => width > 0 && Math.abs(picture.width - width) <= 2 + width * 0.02;

/**
 * Which of `pictures` stands in each place, by the widths that the HTML
 * gives them. The two copies are alike but where one has more, such as a
 * shape that is drawn in one of them only.
 */
export function paired(widths: number[], pictures: RtfPicture[]): (RtfPicture | null)[] {
  if (widths.length === pictures.length) return pictures;
  let next = 0;
  return widths.map((width) => {
    const at = pictures.findIndex((p, i) => i >= next && isAsWide(p, width));
    if (at < 0) return null;
    next = at + 1;
    return pictures[at]!;
  });
}
