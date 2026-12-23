// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { PresetFile } from '../shell/desktop.ts';
import { useWorkspace } from './useWorkspace.ts';
import type { PresetFolder } from './useWorkspace.ts';

function folder(start: PresetFile[] | null) {
  let files = start;
  const saves: PresetFile[][] = [];
  const f: PresetFolder = {
    load: vi.fn(() => Promise.resolve(files)),
    save: vi.fn((next: PresetFile[]) => {
      files = next;
      saves.push(next);
      return Promise.resolve();
    }),
  };
  return { f, saves, files: () => files };
}

describe('presets kept in the config folder (issue #42)', () => {
  beforeEach(() => localStorage.clear());

  it('reads the folder, warns about what it skips, and keeps changes there', async () => {
    const warn = vi.fn();
    const { f, files } = folder([
      { id: 'own-a', text: 'name = "Thesis"\n[panels]\noutline = "end"\nsidebar = "start"' },
      { id: 'own-b', text: 'not toml at all' },
    ]);
    const { result } = renderHook(() => useWorkspace(true, warn, f));
    await waitFor(() => expect(result.current.presets.map((p) => p.name)).toContain('Thesis'));
    expect(warn.mock.calls.map((c) => c[0])).toEqual([
      'Thesis: Skipped the panel “sidebar”, which this version of Quoin does not have.',
      expect.stringMatching(/^The workspace preset own-b\.toml was skipped\. This is not a TOML file/),
    ]);

    act(() => result.current.choose('own-a'));
    expect(result.current.layout).toEqual({ outline: 'end', preview: 'end', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' });
    act(() => result.current.toggle('preview'));
    await waitFor(() => expect(files()![0]!.text).toContain('preview = "hidden"'));
    expect(files()![0]!.text).toContain('[returns]\npreview = "end"');
    // The unreadable file is not written back, so it is gone from the folder.
    expect(files()!.map((x) => x.id)).toEqual(['own-a']);
  });

  it('moves presets from window storage into a folder that has none yet', async () => {
    localStorage.setItem('quoin.presets', JSON.stringify({ current: 'own-x', own: [{ id: 'own-x', name: 'Old', layout: { outline: 'start', preview: 'hidden' } }] }));
    const { f, saves } = folder(null);
    renderHook(() => useWorkspace(true, undefined, f));
    await waitFor(() => expect(saves.length).toBeGreaterThan(0));
    expect(saves.at(-1)!.map((x) => x.id)).toEqual(['own-x']);
    expect(saves.at(-1)![0]!.text).toContain('name = "Old"');
  });

  it('writes nothing until the folder has been read', async () => {
    let answer: (files: PresetFile[]) => void = () => {};
    const f: PresetFolder = { load: () => new Promise((r) => (answer = r)), save: vi.fn(() => Promise.resolve()) };
    const { result } = renderHook(() => useWorkspace(true, undefined, f));
    act(() => void result.current.saveAsPreset());
    expect(f.save).not.toHaveBeenCalled();
    await act(async () => answer([]));
    expect(f.save).toHaveBeenCalled();
  });

  it('duplicates, exports, imports and resets', () => {
    const { result } = renderHook(() => useWorkspace(true, undefined, null));
    act(() => result.current.choose('designer'));
    act(() => result.current.toggle('outline'));
    expect(result.current.changed).toBe(true);
    // A copy takes the layout as it is now, changes included.
    let copy = result.current.current;
    act(() => void (copy = result.current.duplicate('designer')));
    expect(copy.name).toBe('Designer copy');
    expect(result.current.current.id).toBe(copy.id);
    expect(result.current.layout).toEqual({ outline: 'start', preview: 'start', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' });

    act(() => result.current.choose('designer'));
    act(() => result.current.reset());
    expect(result.current.changed).toBe(false);
    expect(result.current.layout).toEqual({ outline: 'hidden', preview: 'start', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' });

    const { name, text } = result.current.toFile(copy.id);
    expect(name).toBe('Designer copy');
    let got = result.current.addFromFile(text);
    act(() => void (got = result.current.addFromFile(text)));
    expect(got).toMatchObject({ ok: true, preset: { name: 'Designer copy 2' }, warnings: [] });
    expect(result.current.current.name).toBe('Designer copy 2');
    expect(result.current.layout).toEqual({ outline: 'start', preview: 'start', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' });
    expect(result.current.addFromFile('= nope')).toMatchObject({ ok: false });
  });
});
