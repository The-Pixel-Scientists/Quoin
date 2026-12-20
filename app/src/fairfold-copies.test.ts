// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Fails when a file copied from Fairfold has been edited here. Change it in
// Fairfold and copy it again with `pnpm fairfold:sync <path to Fairfold>`.

/// <reference types="node" />

import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import manifest from './fairfold/fairfold.json';

describe('copies of Fairfold', () => {
  it.each(manifest.files.map((f) => [f.path, f.sha256] as const))('%s is as Fairfold has it', (path, sha) => {
    const local = join(import.meta.dirname, 'fairfold', path.replace(/^src\//, ''));
    expect(createHash('sha256').update(readFileSync(local)).digest('hex')).toBe(sha);
  });
});
