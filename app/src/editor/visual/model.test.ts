// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { blockAt, build, chipText, columnCount, describeLocked, inPattern, reach, schema, stringValue, toPm, toSource, toSourceRange } from './model.ts';
import type { EditorView, Inline } from './model.ts';
import fresh from './new-view.json';
import sample from './sample-view.json';

// sample-view.json is what the shell's mapper answers for a short document
// with a heading, marks, a reference, maths, nested and numbered lists and
// a figure call, so the map is tested against real offsets.
const view = sample as EditorView;
const bytes = (s: string) => new TextEncoder().encode(s).length;
/** The byte offset of `piece` in the sample's source. */
const at = (piece: string) => bytes(view.source.slice(0, view.source.indexOf(piece)));
/** The source between two byte offsets. */
const slice = (from: number, to: number) => new TextDecoder().decode(new TextEncoder().encode(view.source).slice(from, to));

describe('the visual model', () => {
  const built = build(view);

  it('draws text blocks and skips the breaks between them', () => {
    const kinds: string[] = [];
    built.doc.forEach((n) => kinds.push(n.type.name));
    expect(kinds).toEqual(['heading', 'paragraph', 'item', 'item', 'item', 'item', 'figure', 'figure', 'fixed', 'paragraph']);
    expect(built.doc.child(0).textContent).toBe('Café notes ');
    expect(built.doc.child(2).attrs).toMatchObject({ depth: 0, marker: 'bullet' });
    expect(built.doc.child(3).attrs).toMatchObject({ depth: 1, marker: 'bullet' });
    expect(built.doc.child(4).attrs).toMatchObject({ marker: 'enum' });
  });

  it('numbers items as the pages do, past the lists inside them (issue #246)', () => {
    const lines: [string, number][] = [['+ Welcome', 0], ['+ Budget', 0], ['+ Rent', 1], ['- why', 2], ['+ Bank', 1], ['+ Next', 0], ['+ Date', 1], ['- Bring', 0], ['+ Anew', 0], ['7. Later', 0], ['+ Last', 0], ['Words', 0], ['+ Afresh', 0]];
    let start = 0;
    const blocks = lines.map(([text, depth], index) => {
      const range = { start, end: start + text.length };
      start += text.length + 1;
      return { index, depth, range, inlines: [], kind: { type: text.startsWith('-') ? 'list_item' : text === 'Words' ? 'paragraph' : 'enum_item' } };
    });
    const { doc } = build({ source: lines.map(([t]) => t).join('\n'), blocks } as unknown as EditorView);
    const numbers: (string | null | undefined)[] = [];
    doc.forEach((n) => numbers.push(n.attrs['number'] as string | null | undefined));
    expect(numbers).toEqual(['1.', '2.', '1.', null, '2.', '3.', '1.', null, '1.', '7.', '8.', undefined, '1.']);
  });

  it('shows letters and numerals where the document asks for them (issue #257)', () => {
    const lines: [string, number][] = [['#set enum(full: false, numbering: "(1.a)")', 0], ['+ One', 0], ['+ In', 1], ['+ Deep', 2], ['+ Two', 0], ['#set enum(numbering: "I)")', 0], ['- Dot', 0], ['4. Four', 1], ['#set text(size: 11pt)', 0], ['+ Last', 0]];
    let start = 0;
    const blocks = lines.map(([text, depth], index) => {
      const range = { start, end: start + text.length };
      start += text.length + 1;
      return { index, depth, range, inlines: [], kind: { type: text.startsWith('-') ? 'list_item' : text.startsWith('#') ? 'locked' : 'enum_item' } };
    });
    const { doc } = build({ source: lines.map(([t]) => t).join('\n'), blocks } as unknown as EditorView);
    const numbers: string[] = [];
    doc.forEach((n) => n.attrs['number'] && numbers.push(n.attrs['number'] as string));
    expect(numbers).toEqual(['(1)', '(a)', '(a)', '(2)', 'IV)', 'I)']);
    expect([1, 26, 27, 703].map((n) => inPattern('a', 0, n))).toEqual(['a', 'z', 'aa', 'aaa']);
    expect([1, 4, 1994].map((n) => inPattern('1.i.', 1, n))).toEqual(['i.', 'iv.', 'mcmxciv.']);
    expect(inPattern('①', 0, 3)).toBe('3.');
    // Where the file starts, the template or the main file says; Typst worked out by code cannot be shown.
    const text = '+ One\n#set enum(numbering: n => "x")\n+ Two';
    const code = { source: text, counting: 'a)', blocks: [['enum_item', 0, 5], ['locked', 6, 36], ['enum_item', 37, 42]].map(([type, start, end], index) => ({ index, depth: 0, range: { start, end }, inlines: [], kind: { type } })) };
    const shown: string[] = [];
    build(code as unknown as EditorView).doc.forEach((n) => n.attrs['number'] && shown.push(n.attrs['number'] as string));
    expect(shown).toEqual(['a)', '1.']);
  });

  it('keeps marks on text and shows what it does not own as chips', () => {
    const para = built.doc.child(1);
    const chips: string[] = [];
    let bold = '';
    para.forEach((n) => {
      if (n.type.name === 'chip') chips.push(n.attrs['label'] as string);
      if (n.marks.some((m) => m.type.name === 'strong')) bold += n.text ?? '';
    });
    expect(chips).toEqual(['Café notes', '$x^2$', '1']);
    expect(bold).toBe('bold');
  });

  it('maps every character of text to its source byte and back', () => {
    for (const block of built.blocks) {
      for (const run of block.runs) {
        if (run.exactText === undefined) continue;
        let src = run.src.start;
        let pm = run.pmFrom;
        for (const ch of run.exactText) {
          // At the first character the run before wins (see the next test).
          if (pm > run.pmFrom || run === block.runs[0]) expect(toSource(built, pm)).toBe(src);
          expect(toPm(built, src)).toBe(pm);
          src += bytes(ch);
          pm += ch.length;
        }
        expect(toSource(built, run.pmTo)).toBe(run.src.end);
      }
    }
  });

  it('counts bytes, not characters, after an accent', () => {
    const heading = built.blocks[0]!;
    // "= Café notes": the é is two bytes, so " notes" starts at byte 8.
    expect(toSource(built, heading.pmFrom + 'Café'.length)).toBe(2 + bytes('Café'));
    expect(new TextDecoder().decode(new TextEncoder().encode(view.source).slice(0, 2 + bytes('Café')))).toBe('= Café');
  });

  it('types outside the marks at the edge of bold text', () => {
    const para = built.blocks[1]!;
    // Just after "Some ", where the bold run begins.
    const at = toSource(built, para.pmFrom + 'Some '.length);
    expect(at).toBe(28);
    expect(new TextEncoder().encode(view.source)[at!]).toBe('*'.charCodeAt(0));
  });

  it('knows which block a position is in', () => {
    expect(blockAt(built, built.blocks[2]!.pmFrom)?.kind).toEqual({ type: 'list_item' });
    expect(blockAt(built, built.blocks[4]!.pmTo)?.kind).toEqual({ type: 'enum_item' });
  });

  it('draws a figure as its picture and an editable caption (issue #18)', () => {
    const figure = built.doc.child(6);
    expect(figure.attrs['label']).toBe('dot');
    expect(figure.child(0).type.name).toBe('picture');
    expect(figure.child(0).attrs).toMatchObject({ path: 'a.png', alt: null });
    expect(figure.child(1).type.name).toBe('caption');
    expect(figure.child(1).textContent).toBe('A small dot');
    expect(built.pictures).toEqual([{ call: { start: at('image('), end: at(', caption') }, path: 'a.png', alt: null, look: { width: null, stands: 'middle', fixed: true } }]);
    // Typing in the caption maps into its brackets.
    const caption = built.blocks.find((b) => b.role === 'caption')!;
    expect(toSource(built, caption.pmFrom)).toBe(at('[A *small') + 1);
  });

  it('draws a table as cells, header first, each mapped into its brackets (issue #18)', () => {
    const table = built.doc.child(7).child(0);
    expect(table.type.name).toBe('table');
    expect(table.attrs['columns']).toBe(2);
    const cells: [string, boolean][] = [];
    table.forEach((row) => row.forEach((c) => cells.push([c.textContent, c.attrs['header'] as boolean])));
    // A screen reader is told of the rows (issue #265).
    expect(table.children.map((row) => row.childCount)).toEqual([2, 2, 2]);
    // Each place is the start of its own cell, the rows counted in.
    for (const b of built.blocks.filter((x) => x.role === 'cell')) expect(built.doc.resolve(b.pmFrom)).toMatchObject({ parentOffset: 0, parent: { type: { name: 'cell' } } });
    expect(cells).toEqual([
      ['Name', true],
      ['Age', true],
      ['Ann', false],
      ['30', false],
      ['', false],
      ['Bo', false],
    ]);
    const places = built.blocks.filter((b) => b.role === 'cell').map((b) => [b.cell!.row, b.cell!.column]);
    expect(places).toEqual([
      [0, 0],
      [0, 1],
      [1, 0],
      [1, 1],
      [2, 0],
      [2, 1],
    ]);
    const empty = built.blocks.filter((b) => b.role === 'cell')[4]!;
    // An empty cell types between its brackets.
    const into = toSource(built, empty.pmFrom)!;
    expect(slice(into - 1, into + 1)).toBe('[]');
    expect(empty.cell!.widths).toBe('(1fr, 2fr)');
    expect(empty.cell).toMatchObject({ span: 1, deep: 1, rows: 3, hasHeader: true, part: { name: 'body', from: 1, to: 3 } });
  });

  it('places cells after a merged one by the columns it spans', () => {
    const merged: EditorView = {
      source: '#table(columns: 3, table.cell(colspan: 2)[ab], [c], [d], [e], [f])',
      blocks: [
        {
          index: 0,
          kind: { type: 'paragraph' },
          range: { start: 0, end: 66 },
          depth: 0,
          inlines: [
            {
              type: 'call',
              name: 'table',
              marks: [],
              range: { start: 0, end: 66 },
              args: [
                { type: 'value', name: 'columns', source: '3', range: { start: 16, end: 17 } },
                {
                  type: 'call',
                  name: null,
                  callee: 'table.cell',
                  range: { start: 19, end: 46 },
                  args: [
                    { type: 'value', name: 'colspan', source: '2', range: { start: 39, end: 40 } },
                    { type: 'content', name: null, range: { start: 41, end: 45 }, inlines: [{ type: 'text', text: 'ab', exact: true, marks: [], range: { start: 42, end: 44 } }] },
                  ],
                },
                ...['c', 'd', 'e', 'f'].map((_, i) => ({ type: 'content' as const, name: null, range: { start: 48 + i * 5, end: 51 + i * 5 }, inlines: [] })),
              ],
            },
          ],
        },
      ],
    };
    const b = build(merged);
    const places = b.blocks.map((x) => [x.cell!.row, x.cell!.column, x.cell!.span]);
    expect(places).toEqual([
      [0, 0, 2],
      [0, 2, 1],
      [1, 0, 1],
      [1, 1, 1],
      [1, 2, 1],
    ]);
    expect(b.doc.child(0).child(0).child(0).child(0).attrs['span']).toBe(2);
  });

  it('reads string values and column counts', () => {
    expect(stringValue('"a \\"b\\" \\u{e9}"')).toBe('a "b" é');
    expect(stringValue('none')).toBeNull();
    expect(columnCount('3')).toBe(3);
    expect(columnCount('(1fr, auto, 2cm)')).toBe(3);
    expect(columnCount('(auto,)')).toBe(1);
  });

  it('gives an empty document a paragraph to type in, at the end of the source', () => {
    const empty = build({ source: '// é\n', blocks: [] });
    expect(empty.doc.childCount).toBe(1);
    expect(toSource(empty, 1)).toBe(bytes('// é\n'));
  });

  it('numbers footnotes and shows what a cross-reference points at (issue #19)', () => {
    const chips: Record<string, unknown>[] = [];
    built.doc.descendants((n) => {
      if (n.type.name === 'chip') chips.push(n.attrs);
    });
    expect(chips.find((c) => c['kind'] === 'footnote')).toMatchObject({ label: '1', title: 'Footnote 1: A note. Click to change it.' });
    expect(chips.find((c) => c['kind'] === 'ref')).toMatchObject({ label: 'Café notes', title: 'A cross-reference to the heading “Café notes”. Its number follows the page. Click to change it.' });
    expect(chips.find((c) => c['kind'] === 'label')).toMatchObject({ label: 'intro' });
    const lost = build({ ...view, targets: [] });
    const chip: Record<string, unknown>[] = [];
    lost.doc.descendants((n) => {
      if (n.type.name === 'chip' && n.attrs['kind'] === 'ref') chip.push(n.attrs);
    });
    expect(chip[0]).toMatchObject({ label: '@intro' });
  });

  it('gives another mark of a footnote the number of the first (issue #574)', () => {
    const source = 'a#footnote[One.]<n>b#footnote[Two.]c#footnote(<n>)d#footnote(<x>)\n';
    const at = (s: string) => ({ start: source.indexOf(s), end: source.indexOf(s) + s.length });
    const text = (s: string): Inline => ({ type: 'text', text: s, range: at(s), exact: true, marks: [] });
    const note = (s: string, words: string): Inline => ({ type: 'call', name: 'footnote', marks: [], range: at(s), args: [{ type: 'content', name: null, range: at(`[${words}]`), inlines: [text(words)] }] }) as unknown as Inline;
    const again = (s: string, label: string): Inline => ({ type: 'call', name: 'footnote', marks: [], range: at(s), args: [{ type: 'value', name: null, source: label, range: at(label) }] }) as unknown as Inline;
    const inlines: Inline[] = [note('#footnote[One.]', 'One.'), { type: 'label', name: 'n', range: at('<n>') }, note('#footnote[Two.]', 'Two.'), again('#footnote(<n>)', '<n>'), again('#footnote(<x>)', '<x>')];
    const { doc } = build({ ...view, source, targets: [], blocks: [{ index: 0, kind: { type: 'paragraph' }, range: { start: 0, end: source.length - 1 }, inlines }] as unknown as EditorView['blocks'] });
    const notes: Record<string, unknown>[] = [];
    doc.descendants((n) => {
      if (n.attrs['kind'] === 'footnote') notes.push(n.attrs);
      // Its name does not stand in the words (issue #584).
      if (n.attrs['kind'] === 'label') expect(n.type.spec.toDOM!(n)).toMatchObject(['span', { class: 'q-chip q-chip-label q-chip-note-name' }, 'n']);
    });
    expect(notes.map((n) => n['label'])).toEqual(['1', '2', '1', '*']);
    expect(notes[2]).toMatchObject({ note: 'One.', target: '1', title: 'Footnote 1 again: One. Click to change it.' });
  });

  it('keeps the marks out of a selection of a whole marked word (issue #84)', () => {
    const para = built.blocks[1]!;
    const from = para.pmFrom + 'Some '.length;
    const r = toSourceRange(built, from, from + 'bold'.length);
    expect(slice(r!.from, r!.to)).toBe('bold');
    // An empty selection at the same place still types before the mark.
    expect(toSourceRange(built, from, from)).toEqual({ from: 28, to: 28 });
  });
});

describe('naming locked blocks in plain words', () => {
  it('names settings, rules and the calls starters use', () => {
    expect(describeLocked('#set page(paper: "a4")')).toBe('Page settings: paper: "a4"');
    expect(describeLocked('#show heading: set text(red)')).toBe('Style rule');
    expect(describeLocked('#outline(target: heading.where(level: 2))')).toBe('Table of contents');
    expect(describeLocked('#bibliography("refs.bib")')).toBe('Bibliography');
    expect(describeLocked('#pagebreak()')).toBe('Page break');
    expect(describeLocked('#mystery(1)')).toBeUndefined();
  });

  it('copies the characters Typst has to escape as plain words too (issue #229)', () => {
    const source = '5 \\* 3';
    const range = (start: number, end: number) => ({ start, end });
    const text = (t: string, r: { start: number; end: number }, exact: boolean) => ({ type: 'text', text: t, range: r, exact, marks: [] });
    const block = { index: 0, kind: { type: 'paragraph' }, range: range(0, 6), depth: 0, inlines: [text('5 ', range(0, 2), true), text('*', range(2, 4), false), text(' 3', range(4, 6), true)] };
    const { doc } = build({ source, blocks: [block] } as unknown as EditorView);
    expect(doc.textBetween(0, doc.content.size, '', (leaf) => chipText(leaf))).toBe('5 * 3');
  });

  it('shows the title a document prints, not only that it has one (issue #227)', () => {
    const source = '#title()';
    const block = { index: 0, kind: { type: 'locked' }, range: { start: 0, end: 8 }, depth: 0, inlines: [{ type: 'call', range: { start: 0, end: 8 }, name: 'title', args: [] }] };
    const shown = (settings: unknown) => build({ source, blocks: [block], settings } as unknown as EditorView).doc.firstChild?.attrs['label'] as string;
    expect(shown({ title: 'Harbours of the north' })).toBe('Title: Harbours of the north');
    expect(shown({ title: '' })).toBe('title');
  });
});

it('marks what prints nothing, for Basic to hide (#124, #215)', () => {
  const setting = (source: string) => {
    const range = { start: 0, end: source.length };
    const only = { source, blocks: [{ index: 0, kind: { type: 'locked' }, range, inlines: [] }] } as unknown as EditorView;
    return build(only).doc.firstChild!.attrs['setting'];
  };
  for (const source of ['#set heading(numbering: "1.1")', '#show ref: it => it', '#show: report.with(a: 1)', '#import "look.typ": *', '#let x = 1']) expect(setting(source), source).toBe(true);
  for (const source of ['#letter()', '#settle(1)', '#show-note[Words]', '#mystery[Words]']) expect(setting(source), source).toBe(false);
});

describe('selections that start or end on locked Typst (#114)', () => {
  it('take in whole text blocks up to it', () => {
    const built = build(view);
    const raw = new TextEncoder().encode(view.source);
    const set = built.blocks.find((b) => !b.editable && new TextDecoder().decode(raw.subarray(b.src.start, b.src.end)).startsWith('#set page'))!;
    const after = built.blocks.find((b) => b.editable && b.role === 'block' && b.pmFrom > set.pmTo)!;
    const last = [...built.blocks].reverse().find((b) => b.editable && b.role === 'block')!;
    // From inside the settings to the end of the last text block.
    expect(toSourceRange(built, set.pmFrom, last.pmTo)).toEqual({ from: after.src.start, to: toSource(built, last.pmTo) });
    // From the first text to the settings: the text blocks before it, whole.
    const first = built.blocks.find((b) => b.editable && b.role === 'block')!;
    const before = [...built.blocks].reverse().find((b) => b.editable && b.role === 'block' && b.pmTo <= set.pmFrom)!;
    expect(toSourceRange(built, first.pmFrom, set.pmFrom + 1)).toEqual({ from: toSource(built, first.pmFrom, 'after'), to: before.src.end });
  });
});

it('has a line to write on in a file with nothing in it', () => {
  const built = build({ source: '', blocks: [] });
  expect(built.blocks).toHaveLength(1);
  expect(built.blocks[0]).toMatchObject({ editable: true, keep: true, blank: { start: 0, end: 0 } });
  expect(toSourceRange(built, 1, 1)).toEqual({ from: 0, to: 0 });
});

it('has one too where there is nothing but settings (issue #450)', () => {
  const source = '#set page(width: 85mm, height: 55mm)\n\n';
  const settings = { ...(fresh as EditorView).blocks[0]!, range: { start: 0, end: 36 } };
  const built = build({ source, blocks: [settings] });
  expect(built.blocks.at(-1)).toMatchObject({ editable: true, blank: { start: 38, end: 38 } });
  expect(toSource(built, built.doc.content.size - 1)).toBe(38);
});

it('writes after a tab at the end of a paragraph, not in the code that stands for it (issue #437)', () => {
  const text = (text: string, start: number, end: number, exact: boolean) => ({ type: 'text' as const, text, range: { start, end }, exact, marks: [] });
  const source = '10:00\\u{9}\n';
  const view: EditorView = { source, blocks: [{ index: 0, kind: { type: 'paragraph' }, range: { start: 0, end: 11 }, depth: 0, inlines: [text('10:00', 0, 5, true), text('\t', 5, 10, false), text(' ', 10, 11, false)] }] };
  const built = build(view);
  expect(built.doc.textContent).toBe('10:00\t');
  expect(toPm(built, 10)).toBe(7);
  expect(toSource(built, 7)).toBe(10);
});

describe('reach', () => {
  const doc = schema.node('doc', null, [schema.node('paragraph', null, [schema.text('Two  brown foxes, 👩‍🚒 end')])]);
  const text = doc.textContent;
  /** What goes, from just before or after `mark`. */
  const gone = (at: number, back: boolean, word: boolean) => {
    const to = reach(doc, at + 1, back, word) - 1;
    return text.slice(Math.min(at, to), Math.max(at, to));
  };
  it('is one character as a person sees it', () => {
    expect(gone(text.indexOf(' end'), true, false)).toBe('👩‍🚒');
    expect(gone(text.indexOf('👩‍🚒'), false, false)).toBe('👩‍🚒');
    expect(gone(3, true, false)).toBe('o');
  });
  it('is a word with the space beside it for Ctrl (issue #235)', () => {
    const fox = text.indexOf('foxes');
    expect([gone(fox, true, true), gone(fox + 2, true, true), gone(fox + 5, true, true)]).toEqual(['brown ', 'fo', 'foxes']);
    expect([gone(5, false, true), gone(3, false, true), gone(fox + 5, false, true)]).toEqual(['brown ', '  brown', ', ']);
    expect([gone(0, true, true), gone(text.length, false, true)]).toEqual(['', '']);
  });
});
