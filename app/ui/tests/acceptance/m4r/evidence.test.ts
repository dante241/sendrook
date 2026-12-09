// Screenshot evidence for every fixture screen in both themes plus `main-vi`, and a review file
// with one line per screen pointing at the design artboard (AC-28.e).
//
// | Clause  | Tests |
// | AC-28.e | ac28_e_screenshots_per_screen_and_theme, ac28_e_review_line_per_screen |

import { describe, expect, it } from 'vitest';
import { repoFile, repoFiles } from './helpers';

const DIR = 'agents/planning/sendrook/phases/M4R-ui-redesign/evidence';
const SCREENS = [
  'main', 'main-dark', 'multi-window', 'auth-types', 'editor-details', 'sidebar-ops', 'sidebar-filter', 'workspace-switch',
  'welcome', 'new-workspace', 'workspace-settings', 'onboarding', 'error-toast', 'empty-state', 'shortcut-sheet', 'palette',
  'environments', 'settings', 'cookies', 'file-conflict', 'import', 'code-snippet', 'docs', 'prompt-vars', 'console',
  'ds-controls', 'ds-components', 'ds-foundations',
];

describe('evidence', () => {
  it('ac28_e_screenshots_per_screen_and_theme', () => {
    const files = new Set(repoFiles(DIR));
    const want = [...SCREENS.flatMap((s) => [`${s}-light.png`, `${s}-dark.png`]), 'main-vi.png'];
    expect(want.filter((f) => !files.has(f))).toEqual([]);
  });

  it('ac28_e_review_line_per_screen', () => {
    const review = repoFile(`${DIR}/REVIEW.md`);
    expect(review, `${DIR}/REVIEW.md`).not.toBeNull();
    const lines = review!.split('\n');
    for (const s of SCREENS) {
      const line = lines.filter((l) => new RegExp(`\\b${s}-(light|dark)\\.png\\b`).test(l));
      expect(line.length, `${s}: one review line`).toBeGreaterThanOrEqual(1);
      const art = line[0].match(/docs\/design\/sendrook-ui\/screens\/[^\s)|`]+\.png/);
      expect(art, `${s}: design artboard path`).not.toBeNull();
      expect(repoFile(art![0]), `${art![0]} exists`).not.toBeNull();
    }
  });
});
