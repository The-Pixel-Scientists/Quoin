// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Paragraph and character styles (issue #17). styles-view.json is what the
// shell's mapper answers for a document whose quoin.toml declares a `note`
// and `key-point` paragraph style and a `term` character style.

import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { describe, expect, it, vi } from 'vitest';

import { blockAt, build, toSource } from './model.ts';
import type { EditorView } from './model.ts';
import { StyleDialog } from './StyleDialog.tsx';
import type { WantedStyle } from './StyleDialog.tsx';
import { bulletRule, lookRules, PLAIN_LOOK, styleSheet } from './styleLook.ts';
import { StyleTools } from './StyleTools.tsx';
import type { Place } from './VisualEditor.tsx';
import stored from './styles-view.json';

const view = stored as unknown as EditorView;
const bytes = (s: string) => new TextEncoder().encode(s).length;
const at = (piece: string) => bytes(view.source.slice(0, view.source.indexOf(piece)));

describe('styles in the visual editor (issue #17)', () => {
  const built = build(view);
  const paras = built.blocks.filter((b) => b.role === 'block' && b.kind.type === 'paragraph' && b.editable);

  it('shows a styled paragraph’s text, not its call, and knows its style', () => {
    const note = paras.find((b) => b.style === 'note')!;
    expect(built.doc.textBetween(note.pmFrom, note.pmTo)).toBe('A note on method.');
    expect(note.src.start).toBe(at('[A note'));
    // Typing at the start lands inside the brackets.
    expect(toSource(built, note.pmFrom)).toBe(at('A note'));
    const dom = built.doc.nodeAt(note.pmFrom - 1)!;
    expect(dom.attrs['style']).toBe('note');
  });

  it('shows a character style’s words in the run, marked with the style', () => {
    const plain = paras.find((b) => !b.style)!;
    expect(built.doc.textBetween(plain.pmFrom, plain.pmTo)).toBe('Plain words with a term in them.');
    const termAt = plain.pmFrom + 'Plain words with a '.length;
    const node = built.doc.nodeAt(termAt)!;
    expect(node.text).toBe('term');
    expect(node.marks.map((m) => [m.type.name, m.attrs['name']])).toEqual([['cstyle', 'term']]);
    expect(toSource(built, termAt + 2)).toBe(at('term]') + 2);
    expect(blockAt(built, termAt)).toBe(plain);
  });
});

describe('style tools', () => {
  const styles = view.styles!;
  const paragraph = (style?: string): Place => ({ index: 3, kind: { type: 'paragraph' }, role: 'block', style });

  it('lists the template’s styles and changes a paragraph’s by one edit', async () => {
    const chosen: (string | null)[] = [];
    const { container } = render(<StyleTools styles={styles} place={paragraph('note')} selection={() => ({ from: 5, to: 5 })} setStyle={(s) => chosen.push(s)} apply={() => {}} />);
    const user = userEvent.setup();
    const box = screen.getByRole('combobox', { name: 'Paragraph style' }) as HTMLSelectElement;
    expect([...box.options].map((o) => o.text)).toEqual(['Plain paragraph', 'Note', 'Key point']);
    expect(box.value).toBe('note');
    await user.selectOptions(box, 'Key point');
    await user.selectOptions(box, 'Plain paragraph');
    expect(chosen).toEqual(['key-point', null]);
    const result = await axe.run(container);
    expect(result.violations.map((v) => v.id)).toEqual([]);
  });

  it('styles selected words, asks for a selection first, and takes a style away', async () => {
    const apply = vi.fn();
    let sel = { from: 4, to: 4 };
    render(<StyleTools styles={styles} place={paragraph()} selection={() => sel} setStyle={() => {}} apply={apply} />);
    const user = userEvent.setup();
    const box = screen.getByRole('combobox', { name: 'Character style' });
    await user.selectOptions(box, 'Term');
    expect(apply).not.toHaveBeenCalled();
    expect(screen.getByRole('status').textContent).toBe('Select the words to style first.');
    sel = { from: 4, to: 9 };
    await user.selectOptions(box, 'Term');
    await user.selectOptions(box, 'Remove character style');
    expect(apply.mock.calls.map((c) => c[0])).toEqual([
      { op: 'setCharacterStyle', from: 4, to: 9, style: 'term' },
      { op: 'clearCharacterStyle', at: 4 },
    ]);
    expect(screen.getByRole('status').textContent).toBe('');
  });

  it('offers paragraph styles only in a paragraph', () => {
    render(<StyleTools styles={styles} place={{ index: 0, kind: { type: 'heading', level: 1 }, role: 'block' }} selection={() => null} setStyle={() => {}} apply={() => {}} />);
    expect((screen.getByRole('combobox', { name: 'Paragraph style' }) as HTMLSelectElement).disabled).toBe(true);
    expect(within(screen.getByRole('group', { name: 'Styles' })).getAllByRole('combobox')).toHaveLength(2);
  });
});

describe('how a style looks', () => {
  it('sets in the lines after the first, beside a line down the left too (#435)', () => {
    const hung = { ...PLAIN_LOOK, hang: 1.27 };
    expect(lookRules(hung, true)).toMatchObject({ 'padding-inline-start': '1.27cm', 'text-indent': '-1.27cm' });
    expect(lookRules({ ...hung, bar: '#1f5fa8' }, true)).toMatchObject({ padding: '0.6em 0.75em', 'padding-inline-start': 'calc(0.75em + 1.27cm)' });
    expect(lookRules(hung, false)).toEqual({});
  });
});

describe('styles of one’s own (#305)', () => {
  const look = { ...PLAIN_LOOK, bold: true, fill: '#eef4fb' };
  const own = { paragraph: [{ name: 'note', label: 'Note' }, { name: 'key-finding', label: 'Key finding', look }], character: [{ name: 'term', label: 'Term', look: { ...PLAIN_LOOK, italic: true } }] };
  const open = (props: Partial<Parameters<typeof StyleDialog>[0]> = {}) => {
    const save = vi.fn(async (_: WantedStyle): Promise<string | null> => null);
    const onClose = vi.fn();
    const drawn = render(<StyleDialog styles={own} now={null} use={{ paragraph: true, words: false }} save={save} onClose={onClose} {...props} />);
    return { save, onClose, user: userEvent.setup(), ...drawn };
  };

  it('makes one from a name and a look, shown as it is chosen', async () => {
    const { save, onClose, user, baseElement } = open();
    const make = () => screen.getByRole<HTMLButtonElement>('button', { name: 'Make it and use it here' });
    expect(make().disabled).toBe(true);
    await user.type(screen.getByRole('textbox', { name: 'Name' }), 'Aside');
    await user.click(screen.getByRole('checkbox', { name: 'Bold' }));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Size' }), '14 pt');
    await user.click(screen.getByRole('checkbox', { name: 'Shading behind it' }));
    const words = within(screen.getByRole('img', { name: 'How it looks' })).getByText(/quay/);
    expect(words.style.fontWeight).toBe('700');
    expect(words.style.fontSize).toBe('1.27em');
    expect((await axe.run(baseElement, { rules: { region: { enabled: false } } })).violations.map((v) => v.id)).toEqual([]);
    save.mockResolvedValueOnce('There is a style called Aside already.');
    await user.click(make());
    expect((await screen.findByRole('alert')).textContent).toContain('already');
    expect(onClose).not.toHaveBeenCalled();
    await user.click(make());
    expect(save).toHaveBeenLastCalledWith({ name: null, label: 'Aside', paragraph: true, look: { ...PLAIN_LOOK, bold: true, size: 14, fill: '#eef4fb' } });
    expect(onClose).toHaveBeenCalled();
  });

  it('is for the words that are selected, and then has nothing that only a paragraph has', async () => {
    open({ use: { paragraph: true, words: true } });
    expect(screen.getByRole<HTMLInputElement>('radio', { name: 'Some words' }).checked).toBe(true);
    expect(screen.queryByRole('checkbox', { name: 'Shading behind it' })).toBeNull();
  });

  it('opens on the one the cursor is in, and changes only its own', async () => {
    const { save, user } = open({ now: 'key-finding' });
    const which = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Style' });
    // The template's looks as its author made it.
    expect([...which.options].map((o) => o.text)).toEqual(['A new one', 'Key finding', 'Term']);
    expect(which.value).toBe('key-finding');
    expect(screen.queryByRole('textbox', { name: 'Name' })).toBeNull();
    await user.click(screen.getByRole('checkbox', { name: 'Bold' }));
    await user.click(screen.getByRole('button', { name: 'Change it everywhere' }));
    expect(save).toHaveBeenCalledWith({ name: 'key-finding', label: '', paragraph: true, look: { ...look, bold: false } });
  });

  it('says which one Return goes on with (#520)', async () => {
    const paragraph = own.paragraph.map((s) => (s.look ? { ...s, next: 'note' } : s));
    const { save, user } = open({ styles: { ...own, paragraph } });
    const next = () => screen.getByRole<HTMLSelectElement>('combobox', { name: 'Return at its end starts' });
    expect([...next().options].map((o) => o.text)).toEqual(['Another like it', 'A plain paragraph', 'Note', 'Key finding']);
    await user.selectOptions(screen.getByRole('combobox', { name: 'Style' }), 'Key finding');
    expect(next().value).toBe('note');
    expect([...next().options].map((o) => o.text)).toEqual(['Another like it', 'A plain paragraph', 'Note']);
    await user.selectOptions(next(), 'A plain paragraph');
    await user.click(screen.getByRole('button', { name: 'Change it everywhere' }));
    expect(save).toHaveBeenLastCalledWith({ name: 'key-finding', label: '', paragraph: true, look, next: 'none' });
    await user.selectOptions(next(), 'Another like it');
    await user.click(screen.getByRole('button', { name: 'Change it everywhere' }));
    expect(save).toHaveBeenLastCalledWith({ name: 'key-finding', label: '', paragraph: true, look });
    await user.selectOptions(screen.getByRole('combobox', { name: 'Style' }), 'Term');
    expect(screen.queryByRole('combobox', { name: 'Return at its end starts' })).toBeNull();
  });

  it('shows them in the writing as they look on the page', () => {
    const css = styleSheet(own, 10);
    expect(css).toContain('.q-visual .q-styled[data-style="key-finding"]{font-weight:700;border-inline-start:0;background:#eef4fb;color:#1a1a1a;');
    expect(css).toContain('.q-visual .q-cstyle[data-style="term"]{font-style:italic;text-decoration:none}');
    expect(css).not.toContain('"note"');
    // What is not a name or a colour says nothing.
    const odd = { name: 'x"]{}', label: '', look: { ...look, font: "A'; color: red", colour: 'url(x)' } };
    expect(styleSheet({ paragraph: [odd, { ...odd, name: 'fine' }], character: [] }).split('\n')[0]).toBe('.q-visual .q-styled[data-style="fine"]{font-weight:700;border-inline-start:0;background:#eef4fb;color:#1a1a1a;padding:0.6em 0.75em}.q-visual .q-styled[data-style="fine"]::before{content:none}');
  });
});

it('shows the bullets that the document has, and no code that stands there (#493)', () => {
  expect(bulletRule('[▪]')).toBe('.q-visual .q-bullet::before{content:"▪"}');
  expect(['[ab]', '["]', '[#x]', '([–], [•])', undefined].map(bulletRule)).toEqual(['', '', '', '', '']);
});
