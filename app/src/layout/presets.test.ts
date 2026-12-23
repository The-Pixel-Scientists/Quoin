// SPDX-License-Identifier: AGPL-3.0-or-later

import { beforeEach, describe, expect, it } from 'vitest';

import { PANELS, SHIPPED, cleanLayout, freeName, loadPresets, movePanel, panelsAt, togglePanel } from './presets.ts';
import type { View } from './presets.ts';

describe('panel places (issue #45)', () => {
  it('keeps the registered order on each side, however the layout was made', () => {
    expect(panelsAt({ versions: 'end', slots: 'end', template: 'end', check: 'end', preview: 'end', comments: 'end', outline: 'end' }, 'end')).toEqual(PANELS.map((p) => p.id));
    expect(panelsAt({ outline: 'end', preview: 'end', comments: 'end', versions: 'end', slots: 'end', template: 'end', check: 'end' }, 'end')).toEqual(PANELS.map((p) => p.id));
  });

  it('brings a hidden panel back where it was', () => {
    const designer: View = SHIPPED.find((p) => p.id === 'designer')!;
    const hidden = togglePanel(designer, 'preview');
    expect(hidden.layout.preview).toBe('hidden');
    expect(togglePanel(hidden, 'preview').layout).toEqual(designer.layout);
  });

  it('moves a panel to its other side and nothing else', () => {
    const writer: View = { layout: { outline: 'start', preview: 'end', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' } };
    const moved = movePanel(writer, 'outline');
    expect(moved.layout).toEqual({ outline: 'end', preview: 'end', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' });
    expect(movePanel(moved, 'outline').layout).toEqual(writer.layout);
  });
});

describe('workspace presets (issue #42)', () => {
  beforeEach(() => localStorage.clear());

  it('ships five read-only presets, each laid out differently', () => {
    expect(SHIPPED.map((p) => p.name)).toEqual(['Writer', 'Academic', 'Designer', 'Editor', 'Technical']);
    expect(new Set(SHIPPED.map((p) => JSON.stringify(p.layout))).size).toBe(SHIPPED.length);
  });

  it('loads a stored preset that names unknown panels or sides, keeping what it knows', () => {
    localStorage.setItem(
      'quoin.presets',
      JSON.stringify({ current: 'own-1', own: [{ id: 'own-1', name: 'Mine', layout: { outline: 'end', preview: 'sideways', notes: 'start', comments: 'start' } }, { id: 'writer', name: 'Impostor', layout: {} }, 'junk'] }),
    );
    const kept = loadPresets();
    expect(kept.current).toBe('own-1');
    expect(kept.own).toHaveLength(1);
    expect(kept.own[0]!.layout).toEqual({ outline: 'end', preview: 'end', comments: 'start', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' });
    expect(cleanLayout(null)).toEqual({ outline: 'hidden', preview: 'end', comments: 'hidden', versions: 'hidden', slots: 'hidden', template: 'hidden', check: 'hidden' });
  });

  it('falls back to Writer when storage is unreadable', () => {
    localStorage.setItem('quoin.presets', '{not json');
    expect(loadPresets()).toEqual({ current: 'writer', own: [] });
  });

  it('never gives two presets the same name', () => {
    expect(freeName('Writer (mine)', ['Writer (mine)', 'Writer (mine) 2'])).toBe('Writer (mine) 3');
  });
});
