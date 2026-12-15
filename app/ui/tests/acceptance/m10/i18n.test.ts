// i18n of the Git strings. The Git UI sources have no hard-coded text and no em dash, and neither do
// the `git*.ftl` files. Every contract key is in en and vi with the en sentence of the contract, vi
// differs from en except the status letters, and the `git` screen in vi leaves no translated text in
// English while paths, branch names and commit messages stay as they are.
//
// | Clause  | Tests |
// | AC-27.a | ac27_a_* (the app's own guards `src/lib/i18n` run in the gate) |
// | AC-27.b | ac27_b_* (`cargo test -p sendrook-i18n` runs in the gate) |
// | AC-27.c | ac27_c_* |

import { waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { SOURCES } from '../design-css';
import { localeSources, placeables } from '../harness';
import { mustRead } from '../m4r/helpers';
import { BRANCH, CHANGE_PATHS, CONFLICT_PATH, all, closeGit, find, one, openGit, textNodes, tr } from './helpers';

afterEach(closeGit);

/** Keys of the contract (› UI › Fluent, palette and menu), per file, with their en text. */
const EN: Record<string, Record<string, string>> = {
  'git-bar': {
    'git-bar-clean': 'No changes',
    'git-bar-commit': 'Commit…',
    'git-bar-no-repo': 'Not a Git repository',
    'git-bar-init': 'Initialize',
    'git-bar-missing': 'Git is not installed',
    'git-mark-new': 'New',
    'git-mark-modified': 'Modified',
    'git-mark-conflicted': 'Conflict',
    'git-letter-new': 'A',
    'git-letter-modified': 'M',
    'git-letter-conflicted': '!',
  },
  git: {
    'git-window-title': 'Git',
    'git-side-label': 'Source control',
    'git-branch-new': 'New Branch…',
    'git-branch-name': 'Branch name',
    'git-section-conflicts': 'Conflicts',
    'git-section-changes': 'Changes',
    'git-stage-all': 'Stage All',
    'git-unstage-all': 'Unstage All',
    'git-commit-placeholder': 'Commit message',
    'git-commit-merge': 'Commit Merge',
    'git-branch-create': 'Create Branch',
    'git-sync-push': 'Push',
    'git-sync-pull': 'Pull',
    'git-sync-fetch': 'Fetch',
    'git-cancel': 'Cancel',
    'git-letter-deleted': 'D',
    'git-letter-renamed': 'R',
  },
  'git-conflict': {
    'git-conflict-hint': 'Resolve field by field. Only the request this file describes is affected.',
    'git-conflict-field': 'Field',
    'git-conflict-keep': 'Keep',
    'git-keep-mine': 'Mine',
    'git-keep-theirs': 'Theirs',
    'git-conflict-absent': 'not set',
    'git-use-mine': 'Use Mine',
    'git-use-theirs': 'Use Theirs',
    'git-mark-resolved': 'Mark Resolved',
    'git-merge-abort': 'Abort Merge',
    'git-log-heading': 'Recent commits',
    'git-log-you': 'you',
    'git-diff-binary': 'Binary file',
    'git-diff-empty': 'No changes',
  },
  palette: { 'palette-cmd-git-open': 'Open Git' },
  menu: { 'menu-window-git': 'Git' },
};

/** Keys with placeables, per file, with their en text for `ARGS`. */
const EN_ARGS: Record<string, Record<string, string>> = {
  'git-bar': { 'git-bar-summary': '↑1 · ↓2 · 2 changed' },
  git: { 'git-commit-files': 'Commit 2 Files' },
  'git-conflict': {
    'git-conflict-subtitle': 'Merge conflict · pulled 2 commits from origin',
    'git-conflict-mine': `Mine (${BRANCH})`,
    'git-conflict-theirs': 'Theirs (origin/main)',
  },
};

const ARGS = { ahead: 1, behind: 2, count: 2, commits: 2, remote: 'origin', branch: BRANCH, theirs: 'origin/main' };

/** Status letters, the same in every language. "Git" alone is the product name. */
const SAME = (id: string): boolean => id.startsWith('git-letter-') || tr('en', id, ARGS) === 'Git';

const GIT_FTL = ['git-bar', 'git', 'git-conflict'];

/** Message ids of a Fluent text (attributes and continuation lines skipped). */
function keys(ftl: string): string[] {
  return ftl
    .split('\n')
    .map((l) => /^([a-zA-Z][\w-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => !!k);
}

/** The Git UI sources (relative to `app/ui/src/`). */
function gitSources(): [string, string][] {
  return Object.entries(SOURCES).filter(([p]) => p === 'GitWindow.svelte' || p.startsWith('lib/components/git/') || p === 'lib/ui/PromptDialog.svelte');
}

/** Drops `{…}` expressions and blocks, keeping what is outside them. */
function outsideBraces(s: string): string {
  let out = '';
  let depth = 0;
  for (const ch of s) {
    if (ch === '{') depth++;
    else if (ch === '}') depth = Math.max(0, depth - 1);
    else if (depth === 0) out += ch;
  }
  return out;
}

/** Literal user-facing text in a Svelte template: text nodes and text attributes with letters. */
function hardcoded(src: string): string[] {
  const markup = outsideBraces(
    src
      .replace(/<script[\s\S]*?<\/script>/g, '')
      .replace(/<style[\s\S]*?<\/style>/g, '')
      .replace(/<!--[\s\S]*?-->/g, ''),
  );
  const attrs = [...markup.matchAll(/\s(title|aria-label|placeholder|alt|label)="([^"]*)"/g)].filter((m) => /\p{L}/u.test(m[2])).map((m) => `${m[1]}="${m[2]}"`);
  const nodes = markup
    .replace(/<[^>]*>/g, '\n')
    .split('\n')
    .map((s) => s.trim())
    .filter((s) => /\p{L}/u.test(s));
  return [...attrs, ...nodes];
}

describe('AC-27 Git strings', () => {
  it('ac27_a_git_ui_sources_have_no_hard_coded_text_and_no_em_dash', () => {
    const files = gitSources().map(([p]) => p);
    for (const want of [
      'GitWindow.svelte',
      'lib/components/git/GitBar.svelte',
      'lib/components/git/DiffView.svelte',
      'lib/components/git/ConflictView.svelte',
      'lib/components/git/CommitList.svelte',
      'lib/ui/PromptDialog.svelte',
    ]) {
      expect(files, `app/ui/src/${want}`).toContain(want);
    }
    for (const [path, src] of gitSources()) {
      expect(src.includes('—'), `${path} has an em dash`).toBe(false);
      expect(hardcoded(src), `${path} hard-coded text`).toEqual([]);
    }
  });

  it('ac27_a_no_em_dash_in_the_git_ftl_files', () => {
    for (const lang of ['en', 'vi']) {
      for (const file of [...GIT_FTL, 'palette', 'menu', 'errors']) {
        expect(mustRead(`locales/${lang}/${file}.ftl`).includes('—'), `${lang}/${file}.ftl`).toBe(false);
      }
    }
  });

  it('ac27_b_every_contract_key_is_in_en_and_vi_with_the_contract_en_text', () => {
    for (const lang of ['en', 'vi']) {
      for (const file of Object.keys(EN)) {
        const have = new Set(keys(mustRead(`locales/${lang}/${file}.ftl`)));
        for (const k of [...Object.keys(EN[file]), ...Object.keys(EN_ARGS[file] ?? {})]) expect(have.has(k), `${lang}/${file}.ftl lacks ${k}`).toBe(true);
      }
    }
    for (const table of Object.values(EN)) for (const [k, v] of Object.entries(table)) expect(tr('en', k), k).toBe(v);
    for (const table of Object.values(EN_ARGS)) for (const [k, v] of Object.entries(table)) expect(tr('en', k, ARGS), k).toBe(v);
    expect(tr('en', 'git-bar-summary', { ahead: 1, behind: 0, count: 2 })).toBe('↑1 · 2 changed');
    expect(tr('en', 'git-bar-summary', { ahead: 0, behind: 2, count: 2 })).toBe('↓2 · 2 changed');
  });

  it('ac27_b_en_and_vi_git_ftl_files_have_the_same_keys', () => {
    for (const file of GIT_FTL) {
      const en = keys(mustRead(`locales/en/${file}.ftl`)).sort();
      const vi = keys(mustRead(`locales/vi/${file}.ftl`)).sort();
      expect(vi, `${file}.ftl`).toEqual(en);
    }
  });

  it('ac27_b_vi_differs_from_en_for_every_git_key_but_the_status_letters', () => {
    const ids = [...Object.values(EN), ...Object.values(EN_ARGS)].flatMap((t) => Object.keys(t));
    for (const id of ids.filter((k) => !SAME(k))) expect(tr('vi', id, ARGS), id).not.toBe(tr('en', id, ARGS));
    for (const id of ids.filter((k) => k.startsWith('git-letter-'))) expect(tr('vi', id), id).toBe(tr('en', id));
  });
});

describe('AC-27 the git screen in vi', () => {
  it('ac27_c_labels_are_vi_and_paths_branch_and_messages_are_kept', async () => {
    await openGit({ lang: 'vi' });
    await waitFor(() => expect(all('git-change-row')).toHaveLength(4));
    await waitFor(() => expect(all('git-log-row')).toHaveLength(3));
    await find('git-commit');
    const win = one('git-window')!;
    const nodes = textNodes(win);
    const joined = nodes.join('\n');
    expect(joined).toContain(tr('vi', 'git-section-changes'));
    expect(joined).toContain(tr('vi', 'git-section-conflicts'));
    expect(tr('vi', 'git-section-changes')).not.toBe(tr('en', 'git-section-changes'));

    const en = new Set<string>();
    for (const [path, src] of Object.entries(localeSources())) {
      if (!/\/locales\/en\/git(-bar|-conflict)?\.ftl$/.test(path)) continue;
      for (const id of keys(src).filter((k) => placeables(k).length === 0 && !SAME(k))) {
        const e = tr('en', id);
        if (e !== tr('vi', id)) en.add(e);
      }
    }
    expect(en.size).toBeGreaterThan(0);
    expect(
      nodes.filter((n) => en.has(n)),
      'text nodes still in English',
    ).toEqual([]);

    for (const p of [...CHANGE_PATHS, CONFLICT_PATH]) expect(joined, p).toContain(p);
    expect(win.textContent).toContain(BRANCH);
    expect(joined).toContain('chore: rename staging host');
    expect(joined).toContain('feat: orders v2 requests');
  });
});
