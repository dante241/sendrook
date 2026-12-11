// Default key of `toggle-history` per platform. Its own file: it reloads the module graph for
// each platform, which would detach later boots of the same file from the stores they read.
//
// | Clause  | Tests |
// | AC-15.b | ac15_b_default_keys_per_platform |

import { describe, expect, it, vi } from 'vitest';
import type { Json } from '../harness';
import { load } from '../m4r/helpers';

describe('history shortcut', () => {
  it('ac15_b_default_keys_per_platform', async () => {
    const platform = Object.getOwnPropertyDescriptor(Navigator.prototype, 'platform');
    try {
      for (const [name, key] of [
        ['MacIntel', 'y'],
        ['Linux x86_64', 'h'],
        ['Win32', 'h'],
      ] as const) {
        Object.defineProperty(navigator, 'platform', { value: name, configurable: true });
        vi.resetModules();
        const { effectiveBindings } = await load<Json>('lib/shortcuts.ts');
        const [b] = effectiveBindings({}).get('toggle-history') ?? [];
        expect(b, `${name} default`).toBeTruthy();
        expect(b.key.toLowerCase(), name).toBe(key);
        expect(Boolean(b.alt) || Boolean(b.shift), name).toBe(false);
        if (key === 'y') expect(b.mod_key, name).toBe(true);
        else expect(b.mod_key || Boolean(b.ctrl), name).toBe(true);
      }
    } finally {
      delete (navigator as Json).platform;
      if (platform) Object.defineProperty(Navigator.prototype, 'platform', platform);
      vi.resetModules();
    }
  });
});
