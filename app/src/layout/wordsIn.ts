// SPDX-License-Identifier: AGPL-3.0-or-later

/**
 * The words in a text file. One in an old encoding is refused rather than
 * read wrongly: nothing in the file says which it is, and a wrong guess
 * puts "�" or worse where letters such as é and £ were.
 */
export async function wordsIn(file: File): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  // Notepad's "Unicode" files start by saying what they are.
  const mark = bytes[0] === 0xff && bytes[1] === 0xfe ? 'utf-16le' : bytes[0] === 0xfe && bytes[1] === 0xff ? 'utf-16be' : 'utf-8';
  try {
    return new TextDecoder(mark, { fatal: true }).decode(bytes);
  } catch {
    throw new Error(`${file.name} is in an old text encoding, so some of its letters would come out wrong. Open it in a text editor, save it as UTF-8 and drop it again, or copy its words from there.`);
  }
}
