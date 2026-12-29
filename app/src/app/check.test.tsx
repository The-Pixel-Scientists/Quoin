// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The accessibility check (issue #188): each thing it finds leads to the
// place or the dialog that puts it right.

import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { Edit, EditorView } from '../editor/visual/model.ts';
import sample from '../editor/visual/sample-view.json';
import type * as Desktop from '../shell/desktop.ts';
import { App } from './App.tsx';
import type { Backend, DocumentInfo, Finding } from './backend.ts';
import { countFindings, sayFinding } from './findings.ts';

vi.mock('../shell/desktop.ts', async (original) => ({
  ...(await original<typeof Desktop>()),
  listenToShell: async () => () => {},
  takePendingOpens: async () => ['/docs/report'],
  recentDocuments: async () => [],
  setWindowUnsaved: async () => {},
}));

const PAGE = sample as unknown as EditorView;
const at = (piece: string): [number, number] => {
  const from = new TextEncoder().encode(PAGE.source.slice(0, PAGE.source.indexOf(piece))).length;
  return [from, from + piece.length];
};
const [mathFrom, mathTo] = at('$x^2$');

const FOUND: Finding[] = [
  { kind: 'noTitle', words: '' },
  { kind: 'skippedHeading', level: 4, after: 2, words: 'Deep', page: 1, file: 'main.typ', range: [1, 5] },
  { kind: 'equationAlt', words: '$x^2$', page: 0, file: 'main.typ', range: [mathFrom, mathTo] },
  { kind: 'vagueLink', words: 'here', page: 2 },
];

describe('the accessibility check', () => {
  beforeEach(() => {
    localStorage.clear();
    localStorage.setItem('quoin.mode', 'basic');
  });

  async function setup(findings: Finding[], view: EditorView = PAGE) {
    const edits: Edit[] = [];
    const info: DocumentInfo = { root: '/docs/report', main: 'main.typ', name: 'report', files: ['main.typ'] };
    const backend: Backend = {
      kind: 'desktop',
      open: async () => info,
      create: async () => info,
      saveAs: async () => info,
      files: async () => info.files,
      read: async () => view.source,
      write: async () => {},
      setSource: async () => {},
      compile: async () => ({ diagnostics: [], millis: 1, pages: [], findings }),
      exportDocument: async () => [],
      visual: true,
      editorView: async () => view,
      editorEdit: async (_file, edit) => (edits.push(edit), view),
      highlight: async () => [],
      jumpFromClick: async () => null,
      jumpFromCursor: async () => [],
      equationInWords: async (math) => (math === '$x^2$' ? 'x squared' : null),
    };
    render(<App backend={backend} />);
    await screen.findByRole('textbox', { name: 'Visual editor for main.typ' });
    return { edits, user: userEvent.setup() };
  }

  it('is reached from the status line and lists what it found', async () => {
    const { user } = await setup(FOUND);
    await user.click(await screen.findByRole('button', { name: 'Accessibility: 4 things to put right' }));
    const panel = screen.getByRole('region', { name: 'Accessibility check' });
    const items = within(panel).getAllByRole('listitem');
    expect(items).toHaveLength(4);
    expect(items[1]!.textContent).toContain('A level 4 heading comes straight after level 2');
    expect(items[1]!.textContent).toContain('Page 2, “Deep”');
    expect(items[3]!.textContent).toContain('comes from a Typst package');
    const result = await axe.run(panel);
    expect(result.violations.map((v) => v.id)).toEqual([]);
    await user.click(within(panel).getByRole('button', { name: 'Close' }));
    expect(screen.queryByRole('region', { name: 'Accessibility check' })).toBeNull();
  });

  it('opens Settings for a title, and the equation for its words', async () => {
    const { edits, user } = await setup(FOUND);
    await user.click(await screen.findByRole('button', { name: /^Accessibility:/ }));
    await user.click(screen.getByRole('button', { name: 'Add a title' }));
    const settings = await screen.findByRole('dialog');
    expect(within(settings).getByLabelText(/Title/)).toBeTruthy();
    await user.keyboard('{Escape}');
    await user.click(screen.getByRole('button', { name: 'Describe it: Page 1, “$x^2$”' }));
    const words = await screen.findByRole('textbox', { name: /^In words/ });
    await waitFor(() => expect(document.activeElement).toBe(words));
    await user.type(words, 'x squared');
    await user.click(screen.getByRole('button', { name: 'Save equation' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'replaceMath', from: mathFrom, to: mathTo, math: '$x^2$', alt: 'x squared' }]));
  });

  it('puts one equation in words, to read before saving', async () => {
    const { edits, user } = await setup(FOUND);
    await user.click(await screen.findByRole('button', { name: /^Accessibility:/ }));
    expect(screen.queryByRole('button', { name: /^Put all/ })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Describe it: Page 1, “$x^2$”' }));
    await user.click(await screen.findByRole('button', { name: 'Put it in words' }));
    await waitFor(() => expect((screen.getByRole('textbox', { name: /^In words/ }) as HTMLTextAreaElement).value).toBe('x squared'));
    expect(edits).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'Save equation' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'replaceMath', from: mathFrom, to: mathTo, math: '$x^2$', alt: 'x squared' }]));
  });

  const TWO: Finding[] = [FOUND[2]!, { ...FOUND[2]!, page: 1 }];

  it('puts every equation in words at once', async () => {
    const { edits, user } = await setup(TWO);
    await user.click(await screen.findByRole('button', { name: /^Accessibility:/ }));
    const panel = screen.getByRole('region', { name: 'Accessibility check' });
    expect((await axe.run(panel)).violations.map((v) => v.id)).toEqual([]);
    await user.click(within(panel).getByRole('button', { name: 'Put all 2 equations in words' }));
    await waitFor(() => expect(edits).toEqual([{ op: 'sayEquations' }]));
    expect(await screen.findByText(/^The equations are in words now/)).toBeTruthy();
  });

  it('has no words for equations in a document in another language', async () => {
    const { user } = await setup(TWO, { ...PAGE, settings: { ...PAGE.settings, lang: 'cy' } } as EditorView);
    await user.click(await screen.findByRole('button', { name: /^Accessibility:/ }));
    expect(screen.queryByRole('button', { name: /^Put all/ })).toBeNull();
    await user.click(screen.getAllByRole('button', { name: /^Describe it/ })[0]!);
    await screen.findByRole('textbox', { name: /^In words/ });
    expect(screen.queryByRole('button', { name: 'Put it in words' })).toBeNull();
  });

  it('says so when there is nothing to put right, and stays out of the way', async () => {
    const { user } = await setup([]);
    expect(screen.queryByRole('button', { name: /^Accessibility:/ })).toBeNull();
    await user.keyboard('{Control>}k{/Control}');
    await user.type(screen.getByRole('combobox'), 'accessib');
    await user.keyboard('{Enter}');
    const panel = await screen.findByRole('region', { name: 'Accessibility check' });
    expect(panel.textContent).toContain('Nothing to put right.');
  });

  it('is offered before an export', async () => {
    const { user } = await setup(FOUND);
    await user.keyboard('{Control>}k{/Control}');
    await user.type(screen.getByRole('combobox'), 'export');
    await user.keyboard('{Enter}');
    const dialog = await screen.findByRole('dialog', { name: 'Export' });
    expect(dialog.textContent).toContain('The accessibility check found 4 things to put right.');
    await user.click(within(dialog).getByRole('button', { name: 'See what they are' }));
    expect(await screen.findByRole('region', { name: 'Accessibility check' })).toBeTruthy();
  });

  it('says when there are more than it lists', () => {
    expect([1, 2, 300].map(countFindings)).toEqual(['1 thing', '2 things', '300 or more things']);
  });

  it('has words for every kind', () => {
    expect(sayFinding({ kind: 'skippedHeading', level: 4, after: 2, words: '' }).why).toContain('level 3');
  });
});
