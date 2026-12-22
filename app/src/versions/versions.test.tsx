// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { useState } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../app/App.tsx';
import { sampleBackend } from '../app/backend.ts';
import type { Backend } from '../app/backend.ts';
import { StoreProvider, useStore } from '../app/store.tsx';
import { Toasts } from '../shell/Toasts.tsx';
import { shorten } from './comparing.ts';
import type { Comparison } from './comparing.ts';
import { OpenPublished } from './OpenPublished.tsx';
import { differing, NotPublished, nameFrom } from './publishing.ts';
import type { Clashes, Destination } from './publishing.ts';
import { SettleDialog } from './SettleDialog.tsx';
import { usePublishing } from './usePublishing.ts';
import { sizeOf } from './versions.ts';
import type { Version, VersionsStatus } from './versions.ts';

/** A backend that keeps versions in memory, as the shell would. */
function versioned({ kept = false, refusal = null as string | null, gitAuthor = null as string | null } = {}) {
  const backend: Backend = sampleBackend();
  const history: { version: Version; text: string }[] = [];
  let on = false;
  let keeping = kept;
  let next = 1;
  const read = () => backend.read('main.typ');
  const save = vi.fn(async (note: string, author: string): Promise<Version | null> => {
    const text = await read();
    if (history[0]?.text === text) return null;
    const version = { id: String(next++).padStart(40, '0'), note: note || 'Changed main.typ', author, at: 1_798_000_000 + next * 60 };
    history.unshift({ version, text });
    return version;
  });
  backend.versions = {
    status: async (): Promise<VersionsStatus> =>
      keeping
        ? { kept: 'yes', changes: history[0]?.text === (await read()) ? [] : [{ path: 'main.typ', kind: 'changed' }], onSave: on, gitAuthor, largerFolder: null }
        : { kept: 'no', folder: { files: 3, bytes: 2_400_000 }, refusal, gitAuthor },
    start: async (note, author) => {
      keeping = true;
      return save(note, author);
    },
    save,
    list: async (after) => {
      const from = after ? history.findIndex((h) => h.version.id === after) + 1 : 0;
      return { versions: history.slice(from, from + 2).map((h) => h.version), more: history.length > from + 2 };
    },
    restore: async (id, author) => {
      const savedFirst = await save('', author);
      await backend.write('main.typ', history.find((h) => h.version.id === id)!.text);
      await save('Went back', author);
      return { files: ['main.typ'], savedFirst };
    },
    setOnSave: async (value) => {
      on = value;
    },
  };
  return { backend, history, save };
}

const editor = () => screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Text of main.typ' });

beforeEach(() => localStorage.clear());

describe('versions in Basic', () => {
  beforeEach(() => localStorage.setItem('quoin.mode', 'basic'));

  it('starts in a dialog that says what will be kept, and asks for a name once', async () => {
    const { backend, history } = versioned();
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await editor();
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    const dialog = within(await screen.findByRole('dialog', { name: 'Versions' }));
    expect(await dialog.findByText(/everything in Sample document: 3 files, 2.4 MB/)).toBeTruthy();
    await user.type(dialog.getByRole('textbox', { name: /Your name/ }), 'Ada');
    await user.click(dialog.getByRole('button', { name: 'Save the first version' }));
    expect(await dialog.findByText('First version')).toBeTruthy();
    expect(history[0]!.version.author).toBe('Ada');
    expect(localStorage.getItem('quoin.author')).toBe('Ada');
    expect(dialog.queryByRole('textbox', { name: /Your name/ })).toBeNull();
    expect(dialog.queryByText(/\bgit\b/i)).toBeNull();
    expect(dialog.getByRole<HTMLButtonElement>('button', { name: 'Save version' }).disabled).toBe(true);
    const results = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
    expect(results.violations.map((v) => v.id)).toEqual([]);
  });

  it('says why a loose document cannot have versions', async () => {
    const { backend } = versioned({ refusal: 'This document sits loose among your other files.' });
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await editor();
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    expect(await screen.findByText(/sits loose/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Save the first version' })).toBeNull();
  });
});

describe('versions in Expert', () => {
  beforeEach(() => localStorage.setItem('quoin.mode', 'expert'));

  it('saves unsaved text with the version, then goes back to an older one', async () => {
    const { backend, history } = versioned({ kept: true, gitAuthor: 'Ada' });
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = await editor();
    const original = box.value;
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    const panel = within(await screen.findByRole('region', { name: 'Versions' }));
    await user.type(await panel.findByRole('textbox', { name: /What changed/ }), 'As sent');
    await user.click(panel.getByRole('button', { name: 'Save version' }));
    await panel.findByText('As sent');

    await user.type(box, 'More');
    expect(await panel.findByText('1 file has changed since the last version')).toBeTruthy();
    await user.click(panel.getByRole('button', { name: /^Go back to As sent/ }));
    const ask = within(await screen.findByRole('dialog', { name: 'Go back to this version?' }));
    await user.click(ask.getByRole('button', { name: 'Go back to this version' }));
    await waitFor(() => expect(box.value).toBe(original));
    // The unsaved words went into a version of their own first.
    expect(history.map((h) => h.version.note)).toEqual(['Went back', 'Changed main.typ', 'As sent']);
    expect(history[1]!.text).toBe(`${original}More`);

    // Only two came at first; the rest on asking.
    expect(panel.queryByText('As sent')).toBeNull();
    await user.click(panel.getByRole('button', { name: 'Show older versions' }));
    expect(await panel.findByText('As sent')).toBeTruthy();
  });

  it('saves a version with every save when asked, and one version for a version', async () => {
    const { backend, history, save } = versioned({ kept: true, gitAuthor: 'Ada' });
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = await editor();
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    const panel = within(await screen.findByRole('region', { name: 'Versions' }));
    await user.click(await panel.findByRole('checkbox', { name: /every time I save/ }));
    await waitFor(() => expect(panel.getByRole<HTMLInputElement>('checkbox').checked).toBe(true));
    await user.type(box, 'x');
    await user.keyboard('{Control>}s{/Control}');
    await waitFor(() => expect(history).toHaveLength(1));
    await user.type(box, 'y');
    await user.type(panel.getByRole('textbox', { name: /What changed/ }), 'Named');
    await user.click(panel.getByRole('button', { name: 'Save version' }));
    await panel.findByText('Named');
    expect(save).toHaveBeenCalledTimes(2);
  });

  it('shows what is on disk when going back fails part way', async () => {
    const { backend, history } = versioned({ kept: true, gitAuthor: 'Ada' });
    await backend.versions!.save('First', 'Ada');
    await backend.write('main.typ', 'Second');
    await backend.versions!.save('Second', 'Ada');
    backend.versions!.restore = async () => {
      await backend.write('main.typ', history[1]!.text);
      throw new Error('The disk is full. Some files could not be put back as they were: main.typ.');
    };
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = await editor();
    expect(box.value).toBe('Second');
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    await user.click(await screen.findByRole('button', { name: /^Go back to First/ }));
    await user.click(within(await screen.findByRole('dialog', { name: 'Go back to this version?' })).getByRole('button', { name: 'Go back to this version' }));
    expect(await screen.findByText(/could not go back: The disk is full/)).toBeTruthy();
    expect(box.value).toBe(history[1]!.text);
  });

  it('puts the cursor in the note the first time Save version is chosen', async () => {
    const { backend } = versioned({ kept: true, gitAuthor: 'Ada' });
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await editor();
    await user.keyboard('{Control>}k{/Control}');
    await user.keyboard('Save a version{Enter}');
    const note = await screen.findByRole('textbox', { name: /What changed/ });
    await waitFor(() => expect(document.activeElement).toBe(note));
  });

  it('keeps the document when a version cannot be saved', async () => {
    const { backend, save } = versioned({ kept: true, gitAuthor: 'Ada' });
    save.mockRejectedValueOnce(new Error('A git merge or rebase is part way through in this folder.'));
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await editor();
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    const panel = within(await screen.findByRole('region', { name: 'Versions' }));
    const note = await panel.findByRole<HTMLInputElement>('textbox', { name: /What changed/ });
    await user.type(note, 'Try');
    await user.click(panel.getByRole('button', { name: 'Save version' }));
    expect(await screen.findByText(/The version was not saved: A git merge/)).toBeTruthy();
    expect(note.value).toBe('Try');
  });
});

it('has no versions without the shell', async () => {
  localStorage.setItem('quoin.mode', 'expert');
  render(<App backend={sampleBackend()} />);
  await editor();
  expect(screen.queryByRole('button', { name: 'Versions' })).toBeNull();
});

it('writes sizes a person can read', () => {
  expect([1, 999, 1500, 2_000_000, 34_000_000, 5.2e9].map(sizeOf)).toEqual(['1 byte', '999 bytes', '1.5 KB', '2 MB', '34 MB', '5.2 GB']);
});

describe('publishing', () => {
  beforeEach(() => localStorage.setItem('quoin.mode', 'basic'));

  /** A git website that takes the token `good`, where someone else may have published. */
  function published({ behind = false } = {}) {
    const made = versioned({ kept: true, gitAuthor: 'Ada' });
    let there: Destination | null = null;
    let token = '';
    let sent = 0;
    const set = vi.fn(async (address: string, given: string) => {
      if (address.startsWith('ftp:')) throw new NotPublished('Quoin cannot publish to an address that starts with ftp.', 'other');
      there = { address, kind: 'web', waiting: null };
      if (!given) return null;
      token = given;
      return 'keychain' as const;
    });
    const fetch = vi.fn(async () => {});
    const join = vi.fn(async () => {
      behind = false;
      await made.backend.write('main.typ', '= Joined by Ben\n');
      await made.save('Brought in', 'Ada');
      return { versions: 2, files: ['main.typ'] };
    });
    const forgetToken = vi.fn(async () => {
      token = '';
    });
    made.backend.publishing = {
      destination: async () => there && { ...there, waiting: sent === 0 ? null : made.history.length - sent },
      setDestination: set,
      forgetToken,
      fetch,
      join,
      copy: async () => null,
      clashes: async () => ({ yours: 'a', theirs: 'b', files: [] }),
      settle: async () => ({ versions: 0, files: [] }),
      publish: async () => {
        if (token !== 'good') throw new NotPublished(token ? 'The server did not accept the access token.' : 'The server needs an access token.', 'token');
        if (behind) throw new NotPublished('The published copy has versions this one does not.', 'behind');
        const fresh = made.history.length > sent;
        sent = made.history.length;
        return { sent: fresh };
      },
    };
    return { ...made, set, fetch, join, forgetToken };
  }

  async function open(backend: Backend) {
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await editor();
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    const dialog = within(await screen.findByRole('dialog', { name: 'Versions' }));
    await user.click(await dialog.findByRole('button', { name: 'Save version' }));
    return { user, dialog, section: within(await dialog.findByRole('region', { name: 'Publish' })) };
  }

  it('asks for an address and a token, says what is sent, and counts what is waiting', async () => {
    const { backend, set } = published();
    const { user, section, dialog } = await open(backend);
    await user.click(section.getByRole('button', { name: 'Set up publishing' }));
    expect(section.getByText(/email address git put on it.*anything you have since taken out/)).toBeTruthy();
    expect(section.queryByLabelText('Access token')).toBeNull();

    await user.type(section.getByLabelText('Address'), 'ftp://example.org/r');
    await user.click(section.getByRole('button', { name: 'Publish' }));
    expect((await section.findByRole('alert')).textContent).toMatch(/ftp/);

    await user.clear(section.getByLabelText('Address'));
    await user.type(section.getByLabelText('Address'), 'https://example.org/ada/r.git');
    const token = section.getByLabelText<HTMLInputElement>('Access token');
    expect(token.type).toBe('password');
    await user.type(token, 'good');
    expect((await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } })).violations).toEqual([]);
    await user.click(section.getByRole('button', { name: 'Publish' }));
    expect(await section.findByText('Every version is published.')).toBeTruthy();
    expect(set).toHaveBeenLastCalledWith('https://example.org/ada/r.git', 'good');

    await backend.write('main.typ', '= Changed\n');
    await user.click(dialog.getByRole('button', { name: 'Close' }));
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    const again = within(await screen.findByRole('dialog', { name: 'Versions' }));
    await waitFor(() => expect(again.getByRole<HTMLButtonElement>('button', { name: 'Save version' }).disabled).toBe(false));
    await user.click(again.getByRole('button', { name: 'Save version' }));
    expect(await again.findByText('1 version to publish.')).toBeTruthy();
  });

  it('asks again for a token the website does not take', async () => {
    const { backend, forgetToken } = published();
    const { user, section } = await open(backend);
    await user.click(section.getByRole('button', { name: 'Set up publishing' }));
    await user.type(section.getByLabelText('Address'), 'https://example.org/ada/r.git');
    await user.click(section.getByRole('button', { name: 'Publish' }));
    expect((await section.findByRole('alert')).textContent).toMatch(/needs an access token/);
    await user.type(await section.findByLabelText('Access token'), 'good');
    await user.click(section.getByRole('button', { name: 'Publish' }));
    expect(await section.findByText('Every version is published.')).toBeTruthy();
    expect(section.queryByLabelText('Access token')).toBeNull();

    await user.click(section.getByRole('button', { name: 'Change address' }));
    await user.click(section.getByRole('button', { name: 'Remove the token from this computer' }));
    expect(forgetToken).toHaveBeenCalledOnce();
  });

  it('brings in what someone else has published, and shows it', async () => {
    const { backend, fetch, join } = published({ behind: true });
    const { user, section, dialog } = await open(backend);
    await user.click(section.getByRole('button', { name: 'Set up publishing' }));
    await user.type(section.getByLabelText('Address'), 'https://example.org/ada/r.git');
    await user.type(section.getByLabelText('Access token'), 'good');
    await user.click(section.getByRole('button', { name: 'Publish' }));
    expect((await section.findByRole('alert')).textContent).toMatch(/versions this one does not/);
    await user.click(await section.findByRole('button', { name: 'Bring in new versions' }));
    expect(await section.findByText('Brought in 2 versions.')).toBeTruthy();
    expect(fetch).toHaveBeenCalledOnce();
    expect(join).toHaveBeenCalledOnce();
    await user.click(dialog.getByRole('button', { name: 'Close' }));
    await waitFor(async () => expect((await editor()).value).toContain('Joined by Ben'));
  });

  it('saves what is typed while versions are fetched, before it joins them', async () => {
    localStorage.setItem('quoin.mode', 'expert');
    const { backend, fetch, join } = published();
    await backend.publishing!.setDestination('https://example.org/ada/r.git', 'good');
    let arrive!: () => void;
    fetch.mockImplementationOnce(() => new Promise((r) => (arrive = r)));
    let joined = '';
    join.mockImplementationOnce(async () => {
      joined = `${await backend.read('main.typ')}\n\nBy Ben.`;
      await backend.write('main.typ', joined);
      return { versions: 1, files: ['main.typ'] };
    });
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = await editor();
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    const section = within(await screen.findByRole('region', { name: 'Publish' }));
    await user.click(await section.findByRole('button', { name: 'Bring in new versions' }));
    expect(section.getByText('Bringing in versions…')).toBeTruthy();
    await user.type(box, 'Written meanwhile');
    expect(join).not.toHaveBeenCalled();
    arrive();
    expect(await section.findByText('Brought in 1 version.')).toBeTruthy();
    expect(joined).toContain('Written meanwhile');
    expect(box.value).toBe(joined);
    expect(screen.queryByText(/changed outside Quoin/)).toBeNull();
  });

  it('brings nothing in to a document opened while versions were on their way', async () => {
    const { backend, fetch, join } = published();
    const open = backend.open;
    backend.open = async (path) => ({ ...(await open(path)), root: path });
    const write = vi.spyOn(backend, 'write');
    let arrive!: () => void;
    fetch.mockImplementationOnce(() => new Promise((r) => (arrive = r)));
    let store!: ReturnType<typeof useStore>;
    let publishing!: ReturnType<typeof usePublishing>;
    const reread = async () => {};
    function Probe() {
      store = useStore();
      publishing = usePublishing({ shown: false, kept: 'x', reread });
      return null;
    }
    render(
      <StoreProvider backend={backend}>
        <Probe />
      </StoreProvider>,
    );
    await act(() => store.openPath('/a'));
    let bringing!: Promise<boolean>;
    act(() => void (bringing = publishing!.bringIn()));
    await act(() => store.openPath('/b'));
    act(() => store.edit('Words in the second one'));
    await act(async () => {
      arrive();
      expect(await bringing).toBe(false);
    });
    expect(publishing!.problem!.message).toMatch(/Another document was opened/);
    expect(join).not.toHaveBeenCalled();
    expect(write).not.toHaveBeenCalled();
    expect(store.unsaved).toEqual(['main.typ']);
  });

  it('says what is sent when the folder came with an address', async () => {
    const { backend } = published();
    await backend.publishing!.setDestination('https://example.org/ada/r.git', 'good');
    const { user, section } = await open(backend);
    expect(section.getByText(/anything you have since taken out/)).toBeTruthy();
    await user.click(section.getByRole('button', { name: 'Publish' }));
    expect(await section.findByText('Every version is published.')).toBeTruthy();
    expect(section.queryByText(/anything you have since taken out/)).toBeNull();
  });

  it('always says that a larger repository is sent whole', async () => {
    const { backend } = published();
    await backend.publishing!.setDestination('https://example.org/ada/r.git', 'good');
    const status = backend.versions!.status;
    backend.versions!.status = async () => ({ ...(await status()), largerFolder: '/work' }) as VersionsStatus;
    const { user, section } = await open(backend);
    await user.click(section.getByRole('button', { name: 'Publish' }));
    expect(await section.findByText('Every version is published.')).toBeTruthy();
    expect(section.getByText(/the whole of its current branch, other files included/)).toBeTruthy();
  });
});

describe('settling what two people changed', () => {
  beforeEach(() => localStorage.setItem('quoin.mode', 'basic'));

  const clashes: Clashes = {
    yours: 'a',
    theirs: 'b',
    files: [
      {
        path: 'main.typ',
        places: [
          { kind: 'words', yours: 'We met at the north pier.\n', theirs: 'We met at the south pier.\n' },
          { kind: 'words', yours: '', theirs: 'Bring a torch.\n' },
        ],
      },
      { path: 'pier.png', places: [{ kind: 'file', yours: true, theirs: true }] },
    ],
  };

  async function open() {
    const { backend, save } = versioned({ kept: true, gitAuthor: 'Ada' });
    await save('First', 'Ada');
    const settle = vi.fn(async () => {
      await backend.write('main.typ', '= Settled\n');
      return { versions: 1, files: ['main.typ'] };
    });
    backend.publishing = {
      destination: async () => ({ address: '/shared', kind: 'folder', waiting: 0 }),
      fetch: async () => {},
      join: async () => {
        throw new NotPublished('You and someone else have both changed the same words in main.typ, pier.png. Your document is as you left it.', 'clash');
      },
      clashes: async () => clashes,
      settle,
    } as unknown as Backend['publishing'];
    render(<App backend={backend} />);
    const user = userEvent.setup();
    const box = await editor();
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    const section = within(await screen.findByRole('region', { name: 'Publish' }));
    await user.click(await section.findByRole('button', { name: 'Bring in new versions' }));
    await user.click(await section.findByRole('button', { name: 'Choose what to keep' }));
    const dialog = () => within(screen.getByRole('dialog', { name: 'Settle what you both changed' }));
    return { user, section, dialog, settle, box, before: box.value };
  }

  it('shows both sides of each place, and brings them in once every one has an answer', async () => {
    const { user, section, dialog, settle, box } = await open();
    const finish = () => dialog().getByRole<HTMLButtonElement>('button', { name: 'Bring them in' });
    const first = within(dialog().getByRole('group', { name: '1 of 3: main.typ' }));
    expect(first.getByText('north').tagName).toBe('MARK');
    expect(first.getAllByRole('radio').some((r) => (r as HTMLInputElement).checked)).toBe(false);
    expect((await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } })).violations).toEqual([]);
    await user.click(first.getByRole('radio', { name: 'Both, with yours first' }));
    const second = within(dialog().getByRole('group', { name: '2 of 3: main.typ' }));
    expect(second.queryByRole('radio', { name: /Both/ })).toBeNull();
    await user.click(second.getByRole('radio', { name: 'Take it out, as you did' }));
    expect(dialog().getByText('2 of 3 settled')).toBeTruthy();
    expect(finish().disabled).toBe(true);

    // Leaving changes nothing, and what was answered is still there.
    await user.keyboard('{Escape}');
    expect(settle).not.toHaveBeenCalled();
    await user.click(section.getByRole('button', { name: 'Choose what to keep' }));
    expect(dialog().getByText('2 of 3 settled')).toBeTruthy();

    await user.click(within(dialog().getByRole('group', { name: '3 of 3: pier.png' })).getByRole('radio', { name: 'Their file' }));
    await user.click(finish());
    expect(await section.findByText('Brought in 1 version.')).toBeTruthy();
    expect(settle).toHaveBeenCalledWith(
      'a',
      'b',
      [
        { path: 'main.typ', keep: ['both', 'yours'] },
        { path: 'pier.png', keep: ['theirs'] },
      ],
      expect.any(String),
    );
    expect(box.value).toBe('= Settled\n');
    expect(section.queryByRole('button', { name: 'Choose what to keep' })).toBeNull();
  });

  it('says how sides that differ only by spaces differ, and what goes with a file that is left out', () => {
    const places: Clashes['files'][number]['places'] = [
      { kind: 'words', yours: 'One.\nTwo.\n', theirs: 'One.\n\nTwo.\n' },
      { kind: 'words', yours: '- One\n', theirs: '  - One\n' },
      { kind: 'words', yours: 'One.\nTwo.\n', theirs: 'One.  \nTwo.\n' },
      { kind: 'file', yours: false, theirs: true },
    ];
    render(<SettleDialog clashes={{ yours: 'a', theirs: 'b', files: [{ path: 'main.typ', places }] }} open busy={false} onClose={() => {}} onSettle={() => {}} />);
    const names = (place: number) => within(screen.getByRole('group', { name: `${place} of 4: main.typ` })).getAllByRole('radio').map((r) => (r as HTMLInputElement).labels![0]!.textContent);
    expect(names(1)).toEqual(['Yours, with no empty lineOne.\nTwo.', 'Theirs, with one empty lineOne.\n\nTwo.']);
    expect(names(2)).toEqual(['Yours- One', 'Theirs  - One']);
    expect(names(3)).toEqual(['Yours, with fewer spaces at the ends of linesOne.\nTwo.', 'Theirs, with more spaces at the ends of linesOne.  \nTwo.']);
    expect(names(4)).toEqual(['Leave it out, as you did, along with their changes', 'Their file']);
  });

  it('can take one side everywhere, and says why when that fails', async () => {
    const { user, section, dialog, settle, box, before } = await open();
    settle.mockRejectedValueOnce(new NotPublished('The document has changed since these choices were shown.', 'other'));
    await user.click(dialog().getByRole('button', { name: 'Choose theirs everywhere' }));
    await user.click(dialog().getByRole('button', { name: 'Bring them in' }));
    expect((await section.findByRole('alert')).textContent).toMatch(/has changed since/);
    expect(settle).toHaveBeenCalledWith('a', 'b', [{ path: 'main.typ', keep: ['theirs', 'theirs'] }, { path: 'pier.png', keep: ['theirs'] }], expect.any(String));
    expect(box.value).toBe(before);

    // The answers are still there to try again with.
    await user.click(section.getByRole('button', { name: 'Choose what to keep' }));
    expect(dialog().getByText('3 of 3 settled')).toBeTruthy();
    await user.click(dialog().getByRole('button', { name: 'Bring them in' }));
    expect(await section.findByText('Brought in 1 version.')).toBeTruthy();
    expect(section.queryByRole('button', { name: 'Choose what to keep' })).toBeNull();
  });

  it('finds the words that differ', () => {
    expect(differing('We met at the north pier.', 'We met at the south pier.')).toEqual(['We met at the ', 'north', ' pier.']);
    expect(differing('One two', 'One')).toEqual(['One', ' two', '']);
    expect(differing('Same', 'Same')).toEqual(['Same', '', '']);
  });
});

describe('opening a published document', () => {
  beforeEach(() => localStorage.setItem('quoin.mode', 'basic'));

  function setUp(folder: string | null = '/home/ada/report') {
    const backend = sampleBackend();
    const copy = vi.fn(async (address: string, token: string): Promise<'keychain' | 'memory' | null> => {
      if (address.startsWith('https:') && token !== 'good') throw new NotPublished('The server needs an access token.', 'token');
      return token ? 'keychain' : null;
    });
    backend.publishing = { copy } as unknown as Backend['publishing'];
    const opened = vi.spyOn(backend, 'open');
    const onClose = vi.fn();
    const pick = vi.fn(async (_name: string) => folder);
    render(
      <StoreProvider backend={backend}>
        <OpenPublished open onClose={onClose} pickFolder={pick} />
        <Toasts />
      </StoreProvider>,
    );
    const dialog = within(screen.getByRole('dialog', { name: 'Open a published document' }));
    return { user: userEvent.setup(), dialog, copy, opened, onClose, pick };
  }

  it('makes a copy where the person says, and opens that', async () => {
    const { user, dialog, copy, opened, onClose, pick } = setUp();
    const go = dialog.getByRole<HTMLButtonElement>('button', { name: 'Choose where to keep it' });
    expect(go.disabled).toBe(true);
    expect(dialog.queryByLabelText(/Access token/)).toBeNull();
    await user.type(dialog.getByLabelText('Address'), 'https://example.org/ada/report.git');
    expect((await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } })).violations).toEqual([]);
    await user.click(go);
    // What was typed stays, so only the token has to be put right.
    expect((await dialog.findByRole('alert')).textContent).toBe('The server needs an access token.');
    expect(opened).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    await user.type(dialog.getByLabelText(/Access token/), 'good');
    await user.click(go);
    await waitFor(() => expect(opened).toHaveBeenCalledWith('/home/ada/report'));
    expect(copy).toHaveBeenLastCalledWith('https://example.org/ada/report.git', 'good', '/home/ada/report');
    expect(pick).toHaveBeenLastCalledWith('report');
    expect(onClose).toHaveBeenCalled();
    expect(await screen.findByText('The document is now in /home/ada/report, with all its versions.', undefined, { timeout: 3000 })).toBeTruthy();
  });

  it.each([true, false])('can be closed while a copy is on its way, and then only says how it went (%s)', async (works) => {
    const backend = sampleBackend();
    let end: () => void = () => {};
    const copy = () => new Promise<null>((done, fail) => (end = () => (works ? done(null) : fail(new Error('The server went quiet.')))));
    backend.publishing = { copy } as unknown as Backend['publishing'];
    const opened = vi.spyOn(backend, 'open');
    function Host() {
      const [open, setOpen] = useState(true);
      return <OpenPublished open={open} onClose={() => setOpen(false)} pickFolder={async () => '/home/ada/report'} />;
    }
    render(
      <StoreProvider backend={backend}>
        <Host />
        <Toasts />
      </StoreProvider>,
    );
    const user = userEvent.setup();
    await user.type(screen.getByLabelText('Address'), '/shared/report');
    await user.click(screen.getByRole('button', { name: 'Choose where to keep it' }));
    await user.click(await screen.findByRole('button', { name: 'Close' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    act(() => end());
    expect(await screen.findByText(works ? 'The document is now in /home/ada/report, with all its versions.' : 'The published document could not be copied: The server went quiet.', undefined, { timeout: 3000 })).toBeTruthy();
    expect(opened).not.toHaveBeenCalled();
  });

  it('does nothing when no folder is chosen', async () => {
    const { user, dialog, copy, onClose } = setUp(null);
    await user.type(dialog.getByLabelText('Address'), '/shared/report');
    await user.click(dialog.getByRole('button', { name: 'Choose where to keep it' }));
    expect(copy).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it('names the folder after the address', () => {
    const names = ['https://example.org/ada/report.git', 'git@example.org:ada/report', 'git@example.org:report.git', 'C:\\Shared\\report\\', ' /mnt/report/ '].map(nameFrom);
    expect(names).toEqual(['report', 'report', 'report', 'report', 'report']);
    expect(nameFrom('/')).toBe('Untitled');
  });
});

describe('comparing versions', () => {
  beforeEach(() => localStorage.setItem('quoin.mode', 'basic'));

  const page = { hash: 'a', width: 100, height: 100, svg: '<svg xmlns="http://www.w3.org/2000/svg"><title>marked</title></svg>' };
  const found: Comparison = {
    pages: [page],
    changes: [
      { file: 'main.typ', did: 'changed', what: 'paragraph', drawn: true, at: { page: 0, x: 10, y: 20 }, parts: [{ did: 'kept', text: 'We planted ' }, { did: 'removed', text: 'ten' }, { did: 'added', text: 'twelve' }, { did: 'kept', text: ' trees.' }] },
      { file: 'main.typ', did: 'added', what: 'code', drawn: false, parts: [{ did: 'added', text: '#set text(lang: "cy")' }] },
    ],
    files: [{ path: 'figures/map.png', kind: 'added' }],
  };

  async function open(answer: Comparison = found) {
    const { backend, save, history } = versioned({ kept: true, gitAuthor: 'Ada' });
    await save('First', 'Ada');
    await backend.write('main.typ', '= Second\n');
    await save('Second', 'Ada');
    await backend.write('main.typ', '= Third\n');
    const compare = vi.fn(async () => answer);
    const close = vi.fn(async () => {});
    backend.comparing = { compare, close, exportPdf: async () => {} };
    render(<App backend={backend} />);
    const user = userEvent.setup();
    await editor();
    await user.click(screen.getByRole('button', { name: 'Versions' }));
    await user.click(await screen.findByRole('button', { name: /^What changed since First/ }));
    return { user, compare, close, history, view: within(await screen.findByRole('dialog', { name: 'What changed' })) };
  }

  it('lists every change, marks the place on the page, and passes axe', async () => {
    const { user, compare, close, history, view } = await open();
    const first = history[1]!.version.id;
    expect(compare).toHaveBeenLastCalledWith(first, null, true);
    const change = await view.findByRole('button', { name: /Paragraph changed.*removed:\s*ten.*added:\s*twelve/ });
    expect(view.getByText(/Settings or code added, not marked on the pages/)).toBeTruthy();
    expect(view.getByText('figures/map.png')).toBeTruthy();
    await user.click(change);
    expect(change.getAttribute('aria-current')).toBe('true');
    expect(document.querySelector('[data-caret]')).toBeTruthy();
    expect((await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } })).violations).toEqual([]);

    // Only versions after the first of the two can be the second.
    expect([...view.getByLabelText<HTMLSelectElement>('To').options].map((o) => o.text.split(',')[0])).toEqual(['The document now', 'Second']);
    await user.selectOptions(view.getByLabelText('To'), history[0]!.version.id);
    await user.click(view.getByRole('checkbox', { name: 'Mark the changes' }));
    await waitFor(() => expect(compare).toHaveBeenLastCalledWith(first, history[0]!.version.id, false));
    await user.selectOptions(view.getByLabelText('From'), history[0]!.version.id);
    await waitFor(() => expect(compare).toHaveBeenLastCalledWith(history[0]!.version.id, null, false));

    await user.click(view.getByRole('button', { name: 'Close' }));
    expect(close).toHaveBeenCalled();
    expect(screen.getByRole('dialog', { name: 'Versions' })).toBeTruthy();
  });

  it('says when the pages cannot be drawn, or nothing differs', async () => {
    const { view } = await open({ ...found, pages: null });
    expect(await view.findByText(/has a mistake in it/)).toBeTruthy();
    expect(view.getByRole<HTMLButtonElement>('button', { name: 'Save as PDF' }).disabled).toBe(true);
  });

  it('shortens long stretches that stayed the same', () => {
    const long = 'word '.repeat(60);
    const [before, , after] = shorten([{ did: 'kept', text: long }, { did: 'added', text: 'new' }, { did: 'kept', text: long }]);
    expect(before!.text).toMatch(/^… ?word.{20,50}$/);
    expect(after!.text).toMatch(/^word.{20,50}…$/);
  });
});
