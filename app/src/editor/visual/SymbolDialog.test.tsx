// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { SymbolDialog } from './SymbolDialog.tsx';
import { matching, recentSymbols, SYMBOLS, usedSymbol } from './symbols.ts';

const found = (words: string) => matching(words).flatMap((g) => g.symbols.map((s) => s.char));

describe('special characters', () => {
  beforeEach(() => localStorage.clear());

  it('has each character once, with a name of its own', () => {
    const all = SYMBOLS.flatMap((g) => g.symbols);
    expect(new Set(all.map((s) => s.char)).size).toBe(all.length);
    expect(new Set(all.map((s) => s.name)).size).toBe(all.length);
    expect(all.every((s) => [...s.char].length === 1)).toBe(true);
  });

  it('finds them by name, by other words for them, and by themselves', () => {
    expect(found('degree')).toEqual(['°']);
    expect(found('e acute')).toEqual(['é', 'É']);
    expect(found('capital e acute')).toEqual(['É']);
    expect(found('CHECK mark')).toEqual(['✓']);
    expect(found('nbsp')).toEqual(['\u00a0']);
    expect(found('Ω')).toContain('Ω');
    expect(found('zzz')).toEqual([]);
  });

  it('puts one in the writing, in place of what is selected, and keeps it at hand', async () => {
    const apply = vi.fn(async (): Promise<string | null> => null);
    const onClose = vi.fn();
    const { rerender } = render(<SymbolDialog open at={{ from: 4, to: 4, block: 0 }} apply={apply} onClose={onClose} />);
    const find = screen.getByLabelText('Find by name');
    // Return on its own adds nothing, only what was looked for.
    fireEvent.keyDown(find, { key: 'Enter' });
    expect(apply).not.toHaveBeenCalled();
    fireEvent.change(find, { target: { value: 'euro' } });
    expect(screen.getByText('Enter adds Euro sign')).toBeTruthy();
    fireEvent.keyDown(find, { key: 'Enter' });
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(apply).toHaveBeenCalledWith({ op: 'insertText', at: 4, text: '€' });
    rerender(<SymbolDialog open={false} at={null} apply={apply} onClose={onClose} />);
    rerender(<SymbolDialog open at={{ from: 4, to: 9, block: 0 }} apply={apply} onClose={onClose} />);
    fireEvent.click(within(screen.getByRole('region', { name: 'Used last' })).getByRole('button', { name: 'Euro sign' }));
    await waitFor(() => expect(apply).toHaveBeenLastCalledWith({ op: 'replaceText', from: 4, to: 9, text: '€' }));
  });

  it('says why one could not go in, and stays open', async () => {
    const onClose = vi.fn();
    render(<SymbolDialog open at={{ from: 4, to: 4, block: 0 }} apply={async () => 'Not here.'} onClose={onClose} />);
    fireEvent.click(screen.getByRole('button', { name: 'Tick' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Not here.');
    expect(onClose).not.toHaveBeenCalled();
    expect(recentSymbols()).toEqual([]);
  });

  it('keeps the last twelve, and minds what else is there', () => {
    for (const s of SYMBOLS[5]!.symbols.slice(0, 14)) usedSymbol(s.char);
    usedSymbol('γ');
    expect(recentSymbols().map((s) => s.char).slice(0, 2)).toEqual(['γ', 'ξ']);
    expect(recentSymbols()).toHaveLength(12);
    localStorage.setItem('quoin.symbols', '{"no":1');
    expect(recentSymbols()).toEqual([]);
    localStorage.setItem('quoin.symbols', '[1, "§", "zz"]');
    expect(recentSymbols().map((s) => s.char)).toEqual(['§']);
  });
});
