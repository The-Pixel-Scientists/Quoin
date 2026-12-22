// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../app/App.tsx';
import { sampleBackend } from '../app/backend.ts';
import type { Backend } from '../app/backend.ts';
import { NotPublished } from './publishing.ts';
import type { Destination } from './publishing.ts';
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
    const bringIn = vi.fn(async () => {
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
      bringIn,
      publish: async () => {
        if (token !== 'good') throw new NotPublished(token ? 'The server did not accept the access token.' : 'The server needs an access token.', 'token');
        if (behind) throw new NotPublished('The published copy has versions this one does not.', 'behind');
        const fresh = made.history.length > sent;
        sent = made.history.length;
        return { sent: fresh };
      },
    };
    return { ...made, set, bringIn, forgetToken };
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
    const { backend, bringIn } = published({ behind: true });
    const { user, section, dialog } = await open(backend);
    await user.click(section.getByRole('button', { name: 'Set up publishing' }));
    await user.type(section.getByLabelText('Address'), 'https://example.org/ada/r.git');
    await user.type(section.getByLabelText('Access token'), 'good');
    await user.click(section.getByRole('button', { name: 'Publish' }));
    expect((await section.findByRole('alert')).textContent).toMatch(/versions this one does not/);
    await user.click(await section.findByRole('button', { name: 'Bring in new versions' }));
    expect(await section.findByText('Brought in 2 versions.')).toBeTruthy();
    expect(bringIn).toHaveBeenCalledOnce();
    await user.click(dialog.getByRole('button', { name: 'Close' }));
    await waitFor(async () => expect((await editor()).value).toContain('Joined by Ben'));
  });
});
