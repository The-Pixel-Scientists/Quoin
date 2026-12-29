// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Pasting with formatting (issue #206). The HTML is cut down from what each
// program puts on the clipboard.

import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { readClipboard, readCopied, withPaths } from './clipboard.ts';
import type { Rich, RichRun } from './clipboard.ts';
import { Copier } from './copied.ts';
import { build } from './model.ts';
import type { Edit, EditorView } from './model.ts';
import { VisualEditor } from './VisualEditor.tsx';
import type { VisualEditorHandle } from './VisualEditor.tsx';
import pieces from './pieces-view.json';
import sample from './sample-view.json';

const p = (...runs: (string | RichRun)[]): Rich => ({ type: 'paragraph', runs: runs.map((r) => (typeof r === 'string' ? { text: r } : r)) });
const strong = (text: string): RichRun => ({ text, marks: ['strong'] });

describe('an equation that was copied (issue #568)', () => {
  const inside = '<mi>E</mi><mo>=</mo><msup><mi>c</mi><mn>2</mn></msup>';
  const maths = (more = '') => `<math xmlns="http://www.w3.org/1998/Math/MathML"${more}><semantics><mrow>${inside}</mrow><annotation encoding="application/x-tex">E=c^2</annotation></semantics></math>`;
  const found = (html: string) => (readClipboard(html) ?? []).map((b) => (b.type === 'paragraph' ? b.runs.map((r) => ('text' in r ? r.text : 'equation' in r ? { tex: r.equation.tex, xml: r.equation.xml !== undefined, block: r.block } : r)) : b));
  const katex = (more = '') => `<span class="katex"><span class="katex-mathml">${maths(more)}</span><span class="katex-html" aria-hidden="true"><span class="mord">E</span>=<span class="mord">c2</span></span></span>`;

  it('is there once from a page that draws it with KaTeX', () => {
    expect(found(`<p>So ${katex()} holds.</p><p>And</p><span class="katex-display">${katex(' display="block"')}</span><p>too</p>`)).toEqual([
      ['So ', { tex: 'E=c^2', xml: true, block: false }, ' holds.'],
      ['And'],
      [{ tex: 'E=c^2', xml: true, block: true }],
      ['too'],
    ]);
  });

  it('is found on Wikipedia, on arXiv and where MathJax draws it', () => {
    expect(found('<p>So <span class="mwe-math-element"><img class="mwe-math-fallback-image-inline" alt="{\\displaystyle E=c^{2}}" src="https://a.org/x"></span> holds</p>')).toEqual([['So ', { tex: '{\\displaystyle E=c^{2}}', xml: false, block: false }, ' holds']]);
    expect(readCopied('<b>So</b> <span class="mwe-math-element"><img alt="E" src="https://a.org/x"></span>').pictures).toBe(0);
    expect(found(`<p>So <math alttext="E=c^{2}" display="inline">${inside}</math> holds</p>`)).toEqual([['So ', { tex: 'E=c^{2}', xml: true, block: false }, ' holds']]);
    expect(found(`<p>So</p><mjx-container display="true"><svg><text>E</text></svg><mjx-assistive-mml><math display="block">${inside}</math></mjx-assistive-mml></mjx-container>`)).toEqual([['So'], [{ tex: undefined, xml: true, block: true }]]);
  });

  it('is read from what Word says beside the picture of it', () => {
    const look = "<span lang=EN-GB style='font-family:\"Cambria Math\",serif'>";
    const html = `<html xmlns:m="x"><body><p class=MsoNormal>So ${look}<!--[if gte msEquation 12]><m:oMath><m:sSup><m:sSupPr><m:ctrlPr>${look}</span></m:ctrlPr></m:sSupPr><m:e><i>${look}<m:r><m:rPr><m:sty m:val="p"/></m:rPr>c</m:r></span></i></m:e><m:sup><i>${look}<m:r>2</m:r></span></i></m:sup></m:sSup></m:oMath><![endif]--></span><![if !msEquation]><span><img width=9 src="file:///C:/x.png"></span><![endif]> holds</p></body></html>`;
    const [block] = readClipboard(html)!;
    if (block?.type !== 'paragraph') throw new Error('no paragraph');
    expect(block.runs.map((r) => ('text' in r ? r.text : 'equation' in r ? r.equation.xml : r))).toEqual([
      'So ',
      '<m:oMathPara xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:oMath><m:sSup><m:sSupPr><m:ctrlPr/></m:sSupPr><m:e><m:r><m:rPr><m:sty m:val="p"/></m:rPr><m:t>c</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:oMath></m:oMathPara>',
      ' holds',
    ]);
    expect(readCopied(html).pictures).toBe(0);
    // Word puts a drawing for old programs in there too (issue #581).
    const drawn = `<span style='position:relative'><!--[if gte vml 1]><v:shapetype id="_x0000_t75"><v:f eqn="x"/></v:shapetype><v:shape id="_x0000_i1025" style='width:31.5pt'><v:imagedata src="a.png" o:title="" chromakey="white"/></v:shape><![endif]--><![if !vml]><img width=42 height=30 src="data:image/png;base64,iVBORw0KGgo=" v:shapes="_x0000_i1025"><![endif]></span>`;
    const real = readCopied(html.replace('<span><img width=9 src="file:///C:/x.png"></span>', drawn).replace('</p></body>', '</p><p class=MsoNormal><img width=42 src="data:image/png;base64,iVBORw0KGgo="></p></body>'));
    expect(real.blocks?.map((b) => b.type)).toEqual(['paragraph', 'picture']);
    expect(real.blocks?.[0]).toEqual(block);
    expect([real.pictures, real.files.length]).toEqual([0, 1]);
  });
});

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
    expect(readCopied(word, { plain: true }).blocks).toEqual([p('The first.'), p('The second.')]);
    expect(readClipboard('<p>One line.</p><p>Another.</p>')).toEqual([p('One line.'), p('Another.')]);
    expect(readCopied('<h2>Ports</h2><ul><li><a href="https://a.org">Whitby</a><ul><li><i>Quay</i></li></ul></li></ul>', { plain: true }).blocks).toEqual([p('Ports'), { type: 'list', items: [[p('Whitby'), { type: 'list', items: [[p('Quay')]] }]] }]);
    // Quoin's own text is set out already.
    expect(readCopied('<p class="q-block">One</p><p class="q-block">Two <b>so</b></p>', { plain: true }).blocks).toBeNull();
  });

  it('counts the pictures it leaves out, but not the dots that count readers', () => {
    expect(readCopied('<p>A <b>b</b><img src="file:///C:/x/clip_image001.png"></p><img src="https://a.org/t.gif" width="1" height="1">').pictures).toBe(1);
  });

  /** A picture as Word has it in RTF: whole, and again for old programs. */
  const inRtf = (kind: string, digits: string, goal: number, scale = 100) =>
    `{\\*\\shppict{\\pict{\\*\\picprop\\shplid1025{\\sp{\\sn shapeType}{\\sv 75}}}\\picscalex${scale}\\picscaley${scale}\\picwgoal${goal}\\pichgoal900\\${kind}\\bliptag1{\\*\\blipuid 00ff}\n${digits.slice(0, 4)}\r\n${digits.slice(4)}}}{\\nonshppict{\\pict\\picwgoal${goal}\\wmetafile8 0100}}`;

  it('from Word, with its pictures out of the same copy as RTF (issue #555)', async () => {
    const img = (n: number, width: number, more = '') => `<img width=${width} height=60 src="file:///C:/Temp/clip_image00${n}.png" v:shapes="Picture_x0020_${n}"${more}>`;
    const html = `<p class=MsoNormal align=center style='text-align:center'>${img(1, 200, ' alt="A quay at dawn"')}</p><p class=MsoCaption align=center>Figure <!--[if supportFields]>SEQ<![endif]-->1<!--[if supportFields]><![endif]-->: The quay</p>
      <p class=MsoNormal>Words ${img(2, 100)} more.</p><p class=MsoNormal>${img(3, 50)}</p><img width=1 height=1 src="https://a.org/x.gif">`;
    const rtf = `{\\rtf1{\\header ${inRtf('pngblip', 'aaaaaaaa', 3000)}}${inRtf('pngblip', '89504e470d', 6000, 50)}\\par Words ${inRtf('jpegblip', 'ffd8ffe0', 1500)} more.\\par ${inRtf('emfblip', '01000000', 750)}}`;
    const { blocks, files, pictures, word } = readCopied(html, { rtf: () => rtf });
    expect(blocks).toEqual([
      { type: 'picture', path: '', file: 0, alt: 'A quay at dawn', width: 5.29, caption: [{ text: 'The quay' }] },
      p('Words more.'),
      { type: 'picture', path: '', file: 1, alt: '', width: 2.65 },
    ]);
    expect(files.map((f) => [f.name, f.type])).toEqual([['picture.png', 'image/png'], ['picture.jpg', 'image/jpeg']]);
    expect([...new Uint8Array(await files[0]!.arrayBuffer())]).toEqual([0x89, 0x50, 0x4e, 0x47, 0x0d]);
    // The last is a drawing of Windows' own, which stays behind.
    expect([pictures, word]).toEqual([1, true]);
    // Where one copy has more than the other, they go by their widths.
    const fewer = readCopied(html, { rtf: () => `{\\rtf1 ${inRtf('jpegblip', 'ffd8ffe0', 1500)}}` });
    expect([fewer.pictures, fewer.files.map((f) => f.name)]).toEqual([2, ['picture.jpg']]);
    // One with no file has its caption as words.
    expect(withPaths(blocks!, [null, 'assets/picture.jpg'])).toEqual([p('The quay'), p('Words more.'), { type: 'picture', path: 'assets/picture.jpg', alt: '', width: 2.65 }]);
  });

  it('with each picture named for what is in it, and not for what its address says (issue #580)', () => {
    const img = (bytes: string, type = 'image/png') => `<img src="data:${type};base64,${btoa(bytes)}">`;
    const names = (html: string, rtf = '') => {
      const { files, pictures } = readCopied(`<p>So</p>${html}`, { rtf: () => rtf });
      return [files.map((f) => [f.name, f.type]), pictures];
    };
    expect(names(img('\xff\xd8\xff\xe0\0\x10JFIF') + img('\x89PNG\r\n', 'image/jpg') + img('GIF89a') + img('RIFF\n\r\0\xffWEBPVP8 ', 'image/x-icon'))).toEqual([
      [['picture.jpg', 'image/jpeg'], ['picture.png', 'image/png'], ['picture.gif', 'image/gif'], ['picture.webp', 'image/webp']],
      0,
    ]);
    // One that Typst can't read would leave the document with no pages.
    expect(names(img('BM\0\0') + img(''))).toEqual([[], 2]);
    // The RTF can be wrong of its own.
    expect(names('<img width=100 src="file:///C:/a.png">', `{\\rtf1 ${inRtf('pngblip', 'ffd8ffe0', 1500)}}`)).toEqual([[['picture.jpg', 'image/jpeg']], 0]);
  });

  it('from Word on Windows, with the whole picture and not the small copy (issue #580)', async () => {
    const small = btoa('\xff\xd8\xff\xe0small');
    const img = (width: number) => `<img width=${width} height=60 src="data:image/png;base64,${small}">`;
    const whole = `89504e47${'00'.repeat(20)}`;
    const read = (html: string, rtf: string) => readCopied(`<p class=MsoNormal>So</p>${html}`, { rtf: () => `{\\rtf1 ${rtf}}` }).files.map((f) => f.name);
    expect(read(img(200) + img(100), inRtf('pngblip', whole, 6000, 50) + inRtf('jpegblip', `ffd8ffe0${'00'.repeat(20)}`, 1500))).toEqual(['picture.png', 'picture.jpg']);
    // Not another picture, one that was cropped or turned on the page, or one with less in it.
    const kept = ['picture.jpg'];
    expect(read(img(200), inRtf('pngblip', whole, 6000))).toEqual(kept);
    expect(read(img(200), inRtf('pngblip', whole, 3000).replace('\\picwgoal', '\\piccropt300\\picwgoal'))).toEqual(kept);
    expect(read(img(200), inRtf('pngblip', whole, 3000).replace('shapeType}{\\sv 75', 'rotation}{\\sv 11796480'))).toEqual(kept);
    expect(read(img(200), inRtf('pngblip', '89504e47', 3000))).toEqual(kept);
    expect(read(img(200), inRtf('emfblip', whole, 3000))).toEqual(kept);
    // What Word says of every picture does not count as a change.
    expect(read(img(200), inRtf('pngblip', whole, 3000).replace('shapeType}{\\sv 75', 'fFlipH}{\\sv 0').replace('\\picwgoal', '\\piccropt0\\picwgoal'))).toEqual(['picture.png']);
    // A web page has no need of it.
    expect(readCopied(`<p>So</p>${img(200)}`, { rtf: () => { throw new Error('asked for'); } }).files).toHaveLength(1);
  });

  it('from Word, with colours, captions over tables, sides and its table of contents (issue #555)', () => {
    const html = `<h1>Contents</h1><p class=MsoToc1><a href="#_Toc1">Tides<span style='display:none'>. 1</span></a></p><p class=MsoToc2><a href="#_Toc2">High</a></p>
      <h1 style='color:#1F3864'>Tides</h1>
      <p class=MsoNormal>Mind the <span style='color:#A32020'>red <span style='color:windowtext'>and</span> flag</span>, <span style='color:black'>always</span>.</p>
      <p class=MsoCaption>Table 2.1. Heights</p>
      <table class=MsoTableGrid><tr><td><p class=MsoNormal><b>Port</b></p></td><td><p class=MsoNormal align=right style='text-align:right'><b>Metres</b></p></td></tr><tr><td><p class=MsoNormal>Hull</p></td><td align=right><p class=MsoNormal>7</p></td></tr></table>
      <p class=MsoListBullet style='mso-list:l1 level1 lfo1'><span style='mso-list:Ignore'>·<span>  </span></span>Boats</p>
      <p class=MsoListBullet2 style='mso-list:l6 level1 lfo2'><span style='mso-list:Ignore'>·<span>  </span></span>Tugs</p>
      <p class=MsoListNumber style='mso-list:l3 level1 lfo3'><span style='mso-list:Ignore'>3.<span>  </span></span>Count</p>`;
    const cell = (...of: (string | RichRun)[]) => ({ blocks: [p(...of)], columns: 1, rows: 1 });
    expect(readClipboard(html)).toEqual([
      { type: 'contents', of: 'headings', title: 'Contents' },
      { type: 'heading', level: 1, runs: [{ text: 'Tides' }] },
      p('Mind the ', { text: 'red ', colour: '#a32020' }, 'and', { text: ' flag', colour: '#a32020' }, ', always.'),
      { type: 'table', header: 1, rows: [[cell(strong('Port')), { ...cell(strong('Metres')), side: 'right' }], [cell('Hull'), { ...cell('7'), side: 'right' }]], caption: [{ text: 'Heights' }] },
      { type: 'list', items: [[p('Boats'), { type: 'list', items: [[p('Tugs')]] }]] },
      { type: 'list', start: 3, items: [[p('Count')]] },
    ]);
  });

  it('from Excel, whose cells have their look in rules at the top (issue #555)', () => {
    const html = `<html xmlns:x="urn:schemas-microsoft-com:office:excel"><head><style>
<!-- td {color:black;} .xl65 {font-weight:700;} .xl66 {mso-number-format:0; text-align:center;} --></style></head>
<body><table><tr><td class=xl65>Port</td><td class=xl65>Boats</td><td class=xl65>Flag</td></tr><tr><td>Hull</td><td align=right>12</td><td class=xl66>B</td></tr></table></body></html>`;
    const [table] = readClipboard(html)!;
    expect(table).toMatchObject({ header: 1, rows: [[{}, {}, {}], [{ blocks: [p('Hull')] }, { side: 'right' }, { side: 'center' }]] });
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
    copied.append(new Copier().serializeFragment(build(sample as EditorView).doc.content));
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
    expect(table).toEqual([{ type: 'table', header: 0, rows: [[{ blocks: [p('A')], columns: 1, rows: 1 }, { blocks: [p('B')], columns: 1, rows: 1 }]], caption: [{ text: 'Ports' }] }]);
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
    await waitFor(() => expect(edits.at(-1)).toEqual({ op: 'pasteText', at, text: 'new', plain: true }));
    // Only that once.
    paste(copied);
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ op: 'pasteRich' }));
  });

  it('puts the pictures of a paste in the document first, and says which it could not (issue #555)', async () => {
    const edits: Edit[] = [];
    const [said, done] = [vi.fn(), vi.fn()];
    const saved = vi.fn(async (files: File[]) => ({ paths: files.map((_, i) => (i === 0 ? 'assets/picture.png' : null)), done }));
    const ref = createRef<VisualEditorHandle>();
    render(<VisualEditor ref={ref} file="pieces.typ" view={view} send={async (e) => (edits.push(e), view)} onView={() => {}} onRefused={said} onPastedFiles={saved} />);
    act(() => ref.current!.reveal(at));
    const img = `<img src="data:image/png;base64,${btoa('\x89PNG')}" width="96" alt="A crane">`;
    const kinds: Record<string, string> = { 'text/plain': 'Look', 'text/html': `<p>Look</p>${img}<p>and</p>${img}` };
    fireEvent(screen.getByRole('textbox'), Object.assign(new Event('paste', { bubbles: true, cancelable: true }), { clipboardData: { getData: (k: string) => kinds[k] ?? '', items: [], files: [], types: Object.keys(kinds) } }));
    await waitFor(() => expect(edits).toEqual([{ op: 'pasteRich', at, blocks: [p('Look'), { type: 'picture', path: 'assets/picture.png', alt: 'A crane', width: 2.54 }, p('and')], text: 'Look' }]));
    await waitFor(() => expect(said).toHaveBeenCalledWith('A picture was left out of what you pasted. Copy it on its own and paste it here, or choose Picture.'));
    expect(done).toHaveBeenCalledTimes(1);
  });

  it('has the shell read plain text, which may be written in Markdown (#529)', async () => {
    const { edits, paste } = open();
    paste({ 'text/plain': '## Boats' });
    await waitFor(() => expect(edits).toEqual([{ op: 'pasteText', at, text: '## Boats' }]));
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
