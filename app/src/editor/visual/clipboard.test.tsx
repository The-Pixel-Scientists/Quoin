// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Pasting with formatting (issue #206). The HTML is cut down from what each
// program puts on the clipboard.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { readClipboard, readCopied } from './clipboard.ts';
import type { Rich, RichRun } from './clipboard.ts';
import { copiedAs } from './copied.ts';
import { build } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import pieces from './pieces-view.json';
import sample from './sample-view.json';

const p = (...runs: (string | RichRun)[]): Rich => ({ type: 'paragraph', runs: runs.map((r) => (typeof r === 'string' ? { text: r } : r)) });
const strong = (text: string): RichRun => ({ text, marks: ['strong'] });

describe('what was copied (issue #206)', () => {
  it('from a web page: headings, marks, links, lists, code and quotations', () => {
    const html = `<meta charset="utf-8"><h2 style="font-weight: 700"><b>Tides</b></h2>
      <div><p>The <strong>high</strong> <em>tide</em>&nbsp;
      is <a href="https://a.org/x"><u>here</u></a>, H<sub>2</sub>O and <code>x &lt; 1</code>.<br></p>
      <a href="/home">Home</a></div><script>alert(1)</script>
      <ul><li>One</li><li><p>Two</p><ol start="3"><li>In</li></ol></li></ul>
      <blockquote><p>Said</p></blockquote><hr><pre>a
  b
</pre>`;
    expect(readClipboard(html)).toEqual([
      { type: 'heading', level: 2, runs: [{ text: 'Tides' }] },
      p('The ', strong('high'), ' ', { text: 'tide', marks: ['emph'] }, ' is ', { text: 'here', link: 'https://a.org/x' }, ', H', { text: '2', marks: ['sub'] }, 'O and ', { text: 'x < 1', marks: ['code'] }, '.'),
      p('Home'),
      { type: 'list', items: [[p('One')], [p('Two'), { type: 'list', start: 3, items: [[p('In')]] }]] },
      { type: 'quote', blocks: [p('Said')] },
      { type: 'rule' },
      { type: 'code', text: 'a\n  b' },
    ]);
  });

  it('from any of them: paragraphs in the middle or on the right (issue #226)', () => {
    const html = `<p align="center" style="text-align: center">A</p><p style="text-align: center">B</p><div style="text-align: right"><p>C</p><ul><li>D</li></ul><p style="text-align: left">E</p></div>
      <div class="q-block q-side q-side-center" style="text-align: start"><div class="q-frame-tag" contenteditable="false">Centred</div><div class="q-frame-parts"><div class="q-part">F</div><div class="q-part">G</div></div></div>`;
    expect(readClipboard(html)).toEqual([
      { type: 'aligned', side: 'center', blocks: [p('A'), p('B')] },
      { type: 'aligned', side: 'right', blocks: [p('C')] },
      { type: 'list', items: [[p('D')]] },
      p('E'),
      { type: 'aligned', side: 'center', blocks: [p('F'), p('G')] },
    ]);
  });

  it('from Quoin, with the characters that Typst has to escape', () => {
    const html = '<p class="q-block q-paragraph">5 <span class="q-chip q-chip-fixed-text" contenteditable="false">*</span> 3 <strong><span class="q-chip q-chip-fixed-text" contenteditable="false">#</span>1</strong></p>';
    expect(readClipboard(html)).toEqual([p('5 * 3 ', strong('#1'))]);
  });

  it('from Google Docs, whose whole copy sits in a <b> that is not bold', () => {
    const html = '<b style="font-weight:normal;" id="docs-internal-guid-1"><p dir="ltr"><span style="font-weight:400;font-style:normal;text-decoration:none;vertical-align:baseline;">Plain and </span><span style="font-weight:700;">bold</span><span style="font-style:italic;text-decoration:underline;">both</span></p><ul><li dir="ltr"><p dir="ltr"><span style="font-weight:400">Item</span></p></li></ul></b>';
    expect(readClipboard(html)).toEqual([p('Plain and ', strong('bold'), { text: 'both', marks: ['emph', 'underline'] }), { type: 'list', items: [[p('Item')]] }]);
  });

  it('from Word, whose lists are paragraphs with the marker as text', () => {
    const item = (level: number, marker: string, words: string) => `<p class=MsoListParagraph style='margin-left:36pt;mso-list:l0 level${level} lfo1'><![if !supportLists]><span style='font-family:Symbol'><span style='mso-list:Ignore'>${marker}<span style='font:7pt "Times New Roman"'>&nbsp;&nbsp; </span></span></span><![endif]>${words}<o:p></o:p></p>`;
    const html = `<html><head><style>p.MsoNormal {margin:0}</style></head><body><!--StartFragment--><h1>Plan<o:p></o:p></h1><p class=MsoNormal><b><span style='font-size:12.0pt'>Now</span></b> or
later.<o:p></o:p></p><p class=MsoNormal><o:p>&nbsp;</o:p></p>${item(1, '1.', 'First')}${item(2, 'a)', 'Under')}${item(1, '2.', 'Second')}${item(1, '·', 'Dot')}<!--EndFragment--></body></html>`;
    expect(readClipboard(html)).toEqual([
      { type: 'heading', level: 1, runs: [{ text: 'Plan' }] },
      p(strong('Now'), ' or later.'),
      { type: 'list', start: 1, items: [[p('First'), { type: 'list', start: 1, items: [[p('Under')]] }], [p('Second')]] },
      { type: 'list', items: [[p('Dot')]] },
    ]);
  });

  it('from Word where WebKit has taken its list styles out', () => {
    const item = (margin: string, marker: string, words: string) => `<p class="MsoListParagraphCxSpMiddle" style="margin: 0cm 0cm 0cm ${margin}; text-indent: -18pt;"><span style="font-family: Symbol;"><span>${marker}<span style="font-size: 7pt;">&nbsp;&nbsp;&nbsp;<span class="Apple-converted-space">&nbsp;</span></span></span></span>${words}</p>`;
    expect(readClipboard(item('36pt', '·', 'Dot <b>bold</b>') + item('72pt', '1.', 'In') + item('36pt', '·', 'Dot 2'))).toEqual([
      { type: 'list', items: [[p('Dot ', strong('bold')), { type: 'list', start: 1, items: [[p('In')]] }], [p('Dot 2')]] },
    ]);
    // A list paragraph with no marker is only indented.
    expect(readClipboard('<p class="MsoListParagraph">I am <b>here</b></p>')).toEqual([p('I am ', strong('here'))]);
  });

  it('with each footnote where its number is (issue #270)', () => {
    const word = `<p class=MsoNormal>The quay<a style='mso-footnote-id:ftn1' href="#_ftn1" name="_ftnref1" title=""><span class=MsoFootnoteReference><span style='mso-special-character:footnote'><![if !supportFootnotes]>[1]<![endif]></span></span></a> is old.</p>
      <div style='mso-element:footnote-list'><![if !supportFootnotes]><br clear=all><hr align=left size=1 width="33%"><![endif]>
      <div style='mso-element:footnote' id=ftn1><p class=MsoFootnoteText><a href="#_ftnref1" name="_ftn1">[1]</a> Built in <i>1820</i>.</p><p class=MsoFootnoteText>And again.</p></div></div>`;
    const libre = `<p>The quay<sup><a class="sdfootnoteanc" name="sdfootnote1anc" href="#sdfootnote1sym"><sup>1</sup></a></sup> is old.</p><div id="sdfootnote1"><p><a class="sdfootnotesym" name="sdfootnote1sym" href="#sdfootnote1anc">1</a>Built in 1820. And again.</p></div>`;
    const google = `<p><span>The quay</span><sup><a href="#ftnt1" id="ftnt_ref1">[1]</a></sup><span> is old.</span></p><hr><div><p><a href="#ftnt_ref1" id="ftnt1">[1]</a><span> Built in 1820. And again.</span></p></div>`;
    // WebKit takes the links out, and leaves the names.
    const webkit = word.replace(/href="[^"]*"/g, '');
    for (const html of [word, webkit, libre, google]) expect(readClipboard(html)).toEqual([p('The quay', { footnote: 'Built in 1820. And again.' }, ' is old.')]);
    // A number whose note was not copied stays a number, and an ordinary link to a place is only its words.
    expect(readClipboard('<p>The <b>quay</b><a href="#_ftn1">[1]</a> and <a href="#top">up</a></p>')).toEqual([p('The ', strong('quay'), '[1] and up')]);
    // A note whose number was not copied stays too, and the others still go to theirs.
    const second = '<hr><div id="ftn2"><p><a href="#_ftnref2" name="_ftn2">[2]</a> Rebuilt.</p></div>';
    expect(readClipboard(`<p>The <b>end</b>.</p>${second}`)).toEqual([p('The ', strong('end'), '.'), { type: 'rule' }, p('[2] Rebuilt.')]);
    expect(readClipboard(word + second)).toEqual([p('The quay', { footnote: 'Built in 1820. And again.' }, ' is old.'), { type: 'rule' }, p('[2] Rebuilt.')]);
  });

  it('as plain text, with its paragraphs, lists and tables still apart (issue #270)', () => {
    const word = '<p class=MsoNormal>The <b>first</b>.</p><p class=MsoNormal>The second.</p>';
    expect(readCopied(word, true).blocks).toEqual([p('The first.'), p('The second.')]);
    expect(readClipboard('<p>One line.</p><p>Another.</p>')).toEqual([p('One line.'), p('Another.')]);
    expect(readCopied('<h2>Ports</h2><ul><li><a href="https://a.org">Whitby</a><ul><li><i>Quay</i></li></ul></li></ul>', true).blocks).toEqual([p('Ports'), { type: 'list', items: [[p('Whitby'), { type: 'list', items: [[p('Quay')]] }]] }]);
    // Quoin's own text is set out already.
    expect(readCopied('<p class="q-block">One</p><p class="q-block">Two <b>so</b></p>', true).blocks).toBeNull();
  });

  it('counts the pictures it leaves out, but not the dots that count readers', () => {
    expect(readCopied('<p>A <b>b</b><img src="file:///C:/x/clip_image001.png"></p><img src="https://a.org/t.gif" width="1" height="1">').pictures).toBe(1);
  });

  it('has a bibliography’s entries as paragraphs, not bullets', () => {
    const entry = (words: string) => `<p class=MsoListParagraph style='margin-left:0cm;mso-list:l0 level1 lfo1'>${words}</p>`;
    expect(readClipboard(entry('Lee, <i>Tides</i>.') + entry('Ray, B.'))).toEqual([p('Lee, ', { text: 'Tides', marks: ['emph'] }, '.'), p('Ray, B.')]);
  });

  it('from a table, with its heading rows and joined cells', () => {
    const html = '<table><thead><tr><th colspan="2">Port</th></tr></thead><tbody><tr><td><p>Whitby</p></td><td><h3>Big</h3></td></tr></tbody></table>';
    expect(readClipboard(html)).toEqual([
      {
        type: 'table',
        header: 1,
        rows: [[{ blocks: [p('Port')], columns: 2, rows: 1 }], [{ blocks: [p('Whitby')], columns: 1, rows: 1 }, { blocks: [p(strong('Big'))], columns: 1, rows: 1 }]],
      },
    ]);
    // A table of one cell is a box in an email.
    expect(readClipboard('<table><tr><td><p>In a <b>box</b></p></td></tr></table>')).toEqual([p('In a ', strong('box'))]);
  });

  it('the authors of a citation as part of the sentence', () => {
    expect(readClipboard('<p><span class="q-chip q-chip-cite" data-target="smith" data-form="prose">Smith (2020)</span></p>')).toEqual([p({ reference: 'smith', form: 'prose', shown: 'Smith (2020)' })]);
  });

  it('the year alone of a citation from Quoin', () => {
    expect(readClipboard('<p>Smith (<span class="q-chip q-chip-cite" data-target="smith" data-form="year">2020</span>)</p>')).toEqual([p('Smith (', { reference: 'smith', form: 'year', shown: '2020' }, ')')]);
  });

  it('from Quoin itself, with its lists, tables, links and references', () => {
    const copied = document.createElement('div');
    copied.append(copiedAs.serializeFragment(build(sample as EditorView).doc.content));
    const blocks = readClipboard(copied.innerHTML)!;
    const table = blocks.find((b) => b.type === 'table');
    expect(table).toMatchObject({ header: 1 });
    expect(table?.type === 'table' && table.rows.map((r) => r.length)).toEqual([2, 2, 2]);
    expect(blocks.some((b) => b.type === 'list')).toBe(true);
    expect(JSON.stringify(blocks)).not.toMatch(/alt text|leaves alone/i);
  });

  it('from Quoin itself, with what stands in a line as a chip', () => {
    const chip = (kind: string, shown: string, data = '') => `<span class="q-chip q-chip-${kind}" contenteditable="false" ${data}>${shown}</span>`;
    const html = `<p class="q-block">Run ${chip('raw', 'x &lt; 1')} ${chip('math', '$x^2$')} at ${chip('link', 'https://a.org')}${chip('linebreak', '↵')}by ${chip('cite', 'Smith, 2020', 'data-target="smith" data-words="p. 3"')}${chip('footnote', '1', 'data-words="A note."')}${chip('entry', 'index', 'data-entry="{&quot;type&quot;:&quot;index&quot;,&quot;word&quot;:&quot;run&quot;,&quot;under&quot;:null}"')}${chip('entry', 'index', 'data-entry="{&quot;type&quot;:&quot;other&quot;}"')}${chip('label', 'here')}</p>`;
    expect(readClipboard(html)).toEqual([
      p('Run ', { text: 'x < 1', marks: ['code'] }, ' ', { math: '$x^2$' }, ' at ', { text: 'https://a.org', link: 'https://a.org' }, { break: true }, 'by ', { reference: 'smith', words: 'p. 3', shown: 'Smith, 2020' }, { footnote: 'A note.' }, { entry: { type: 'index', word: 'run' } }),
    ]);
  });

  it('with what a page writes in its own way', () => {
    expect(readClipboard('<pre>a<br>b</pre>')).toEqual([{ type: 'code', text: 'a\nb' }]);
    expect(readClipboard('<p>Ask <span contenteditable="false">@Sam</span> <b>now</b></p>')).toEqual([p('Ask @Sam ', strong('now'))]);
    for (const start of ['-1', '1.5', 'x', '']) expect(readClipboard(`<ol start="${start}"><li>A</li></ol>`)).toEqual([{ type: 'list', start: 1, items: [[p('A')]] }]);
    const table = readClipboard('<table><caption>Ports</caption><tr><td colspan="-2">A</td><td rowspan="1.5">B</td></tr></table>');
    expect(table).toEqual([p('Ports'), { type: 'table', header: 0, rows: [[{ blocks: [p('A')], columns: 1, rows: 1 }, { blocks: [p('B')], columns: 1, rows: 1 }]] }]);
  });

  it('is nothing when it is only plain words, which paste from the plain text', () => {
    expect(readClipboard('<p>One</p><div style="color:red">Two <span style="font-weight:400">more</span></div>')).toBeNull();
    expect(readClipboard('')).toBeNull();
  });
});

describe('pasting', () => {
  const view = pieces as EditorView;
  const at = view.source.indexOf('words');
  function open(png = new ArrayBuffer(0)) {
    const edits: Edit[] = [];
    const onDropFiles = vi.fn();
    const said = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="pieces.typ" view={view} send={async (e) => (edits.push(e), view)} onView={() => {}} onRefused={said} onDropFiles={onDropFiles} pastedPicture={async () => png} />);
    act(() => ref.current!.reveal(at));
    const box = screen.getByRole('textbox');
    const paste = (kinds: Record<string, string>, files: File[] = []) => {
      const event = new Event('paste', { bubbles: true, cancelable: true });
      const data = { getData: (k: string) => kinds[k] ?? '', items: [], files, types: [...Object.keys(kinds), ...(files.length > 0 ? ['Files'] : [])] };
      Object.assign(event, { clipboardData: data });
      fireEvent(box, event);
      return data;
    };
    return { edits, onDropFiles, box, paste, said, ref };
  }
  const copied = { 'text/plain': 'new', 'text/html': '<b>new</b>' };

  it('keeps the formatting, and leaves it out with Ctrl+Shift+V', async () => {
    const { edits, box, paste } = open();
    paste(copied);
    await waitFor(() => expect(edits).toEqual([{ op: 'pasteRich', at, blocks: [p(strong('new'))], text: 'new' }]));
    fireEvent.keyDown(box, { key: 'V', ctrlKey: true, shiftKey: true });
    paste(copied);
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'pasteText', at, text: 'new' }));
    // Only that once.
    paste(copied);
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'pasteRich' }));
  });

  it('gives back what was selected when the paste is refused', async () => {
    const edits: Edit[] = [];
    const said = vi.fn();
    const ref = createRef<VisualEditorHandle>();
    const send = async (e: Edit) => {
      edits.push(e);
      if (e.op === 'pasteText') throw new Error('Merged cells are in the way.');
      return view;
    };
    render(<VisualEditor ref={ref} file="pieces.typ" view={view} send={send} onView={() => {}} onRefused={said} />);
    act(() => void ref.current!.find('words', true, 0));
    const data = { getData: (k: string) => (k === 'text/plain' ? 'a\tb' : ''), items: [], files: [], types: ['text/plain'] };
    fireEvent(screen.getByRole('textbox'), Object.assign(new Event('paste', { bubbles: true, cancelable: true }), { clipboardData: data }));
    await waitFor(() => expect(edits.map((e) => e.op)).toEqual(['deleteRange', 'pasteText', 'undo']));
    expect(said).toHaveBeenCalledWith('Merged cells are in the way.');
  });

  it('takes away what was cut, once it is on the clipboard', async () => {
    const { edits, box, ref } = open();
    act(() => void ref.current!.find('words', true, 0));
    const held = { setData: vi.fn(), clearData: vi.fn() };
    const event = Object.assign(new Event('cut', { bubbles: true, cancelable: true }), { clipboardData: held });
    fireEvent(box, event);
    expect(held.setData).toHaveBeenCalledWith('text/plain', 'words');
    await waitFor(() => expect(edits).toEqual([{ op: 'deleteRange', from: at, to: at + 5 }]));
  });

  it('cuts nothing that could not be pasted', async () => {
    const { edits, box, said } = open();
    box.focus();
    getSelection()!.selectAllChildren(box);
    fireEvent(document, new Event('selectionchange'));
    fireEvent(box, Object.assign(new Event('cut', { bubbles: true, cancelable: true }), { clipboardData: { setData: vi.fn(), clearData: vi.fn() } }));
    await waitFor(() => expect(said).toHaveBeenCalledWith(expect.stringMatching(/^Nothing was cut/)));
    expect(edits).toEqual([]);
  });

  it('says when a picture was left out', async () => {
    const { paste, said } = open();
    paste({ 'text/plain': 'new', 'text/html': '<b>new</b><img src="file:///x.png">' });
    await waitFor(() => expect(said).toHaveBeenCalledWith(expect.stringMatching(/^A picture was left out/)));
  });

  it('asks for the picture where a paste says nothing of it', async () => {
    const { onDropFiles, paste } = open(new ArrayBuffer(3));
    paste({});
    await waitFor(() => expect(onDropFiles).toHaveBeenCalledTimes(1));
    expect(onDropFiles.mock.calls[0]![0].files[0]).toMatchObject({ name: 'image.png', size: 3 });
    expect(onDropFiles.mock.calls[0]![1]).toBe(at);
    paste(copied);
    expect(onDropFiles).toHaveBeenCalledTimes(1);
  });

  it('takes a picture as a dropped one, unless there are words with it', async () => {
    const { edits, onDropFiles, paste } = open();
    const picture = new File(['x'], 'image.png', { type: 'image/png' });
    const data = paste({ 'text/html': '<img src="https://a.org/x.png">' }, [picture]);
    expect(onDropFiles).toHaveBeenCalledWith(data, at);
    paste({ 'text/plain': 'A1', 'text/html': '<table><tr><td>A1</td></tr></table>' }, [picture]);
    await waitFor(() => expect(edits).toEqual([{ op: 'pasteText', at, text: 'A1' }]));
    expect(onDropFiles).toHaveBeenCalledTimes(1);
  });
});
