import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { GitCommit, GitConflict, GitRepo } from '../../bindings';
import { setLang } from '../../i18n';
import { resetGit } from '../../stores/git';
import CommitList from './CommitList.svelte';
import ConflictView from './ConflictView.svelte';
import DiffView from './DiffView.svelte';

// The Git window content over the fixture data: a diff tagged by line kind, a conflicted request
// resolved field by field or by one whole side, a non-request conflict shown as two texts, and the
// recent commits with author (or `you`) and age.

const PATH = 'orders/create-order.req.yaml';
const HOUR = 3_600_000;

const repo = (patch: Partial<GitRepo> = {}): GitRepo => ({
  branch: 'feature/orders-v2',
  head: '9de62d2',
  upstream: 'origin/main',
  ahead: 1,
  behind: 2,
  merging: { theirs: 'origin/main', remote: 'origin', commits: 2 },
  ...patch,
});

const conflict = (patch: Partial<GitConflict> = {}): GitConflict => ({
  path: PATH,
  item: null,
  base: null,
  ours: null,
  theirs: null,
  fields: [
    { key: 'url', ours: '{{baseUrl}}/v2/orders', theirs: '{{baseUrl}}/orders' },
    { key: 'headers.Idempotency-Key', ours: '{{$uuid}}', theirs: null },
    { key: 'body.currency', ours: '"VND"', theirs: '"USD"' },
    { key: 'settings.timeout', ours: null, theirs: '5000' },
  ],
  ours_text: null,
  theirs_text: null,
  ...patch,
});

const STATUS = { available: true, repo: repo(), files: [], items: [] };

function mock(c: GitConflict = conflict()) {
  mockCommands({
    git_conflict: () => c,
    git_resolve: () => null,
    git_merge_abort: () => null,
    git_status: () => STATUS,
    git_diff: ({ path, staged }) => ({ path, staged, binary: false, text: '@@ -1,2 +1,2 @@\n a\n-b\n+c\n' }),
  });
}

const byId = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const allById = (id: string, root: ParentNode = document) => Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const row = (key: string) => allById('git-conflict-field').find((r) => r.dataset.field === key)!;

async function openConflict(c?: GitConflict) {
  mock(c);
  render(ConflictView, { path: c?.path ?? PATH, repo: repo() });
  await waitFor(() => expect(calls('git_conflict')).toEqual([{ path: c?.path ?? PATH }]));
}

afterEach(() => {
  cleanup();
  resetGit();
  setLang('en');
});

describe('DiffView', () => {
  it('asks git_diff for its side and tags hunk, context, added and deleted lines', async () => {
    mock();
    render(DiffView, { path: 'demo/post-json.req.yaml', staged: true });
    await waitFor(() => expect(byId('git-diff')).not.toBeNull());
    expect(calls('git_diff')).toEqual([{ path: 'demo/post-json.req.yaml', staged: true }]);
    const kinds = Array.from(byId('git-diff')!.querySelectorAll<HTMLElement>('[data-kind]')).map((l) => [l.dataset.kind, l.textContent]);
    expect(kinds).toEqual([
      ['hunk', '@@ -1,2 +1,2 @@'],
      ['ctx', ' a'],
      ['del', '-b'],
      ['add', '+c'],
    ]);
  });

  it('says a binary file or an empty diff instead of lines', async () => {
    mockCommands({ git_diff: ({ path, staged }) => ({ path, staged, binary: true, text: '' }) });
    render(DiffView, { path: 'logo.png', staged: false });
    await waitFor(() => expect(text(byId('git-diff-binary'))).toBe('Binary file'));
    expect(byId('git-diff')).toBeNull();
  });
});

describe('ConflictView', () => {
  it('titles the file with the merge subtitle and hint, and lists the fields with both sides', async () => {
    await openConflict();
    await waitFor(() => expect(allById('git-conflict-field')).toHaveLength(4));
    expect(text(byId('git-conflict-title'))).toBe('create-order.req.yaml');
    expect(text(byId('git-conflict-subtitle'))).toBe('Merge conflict · pulled 2 commits from origin');
    expect(text(document.body)).toContain('Resolve field by field. Only the request this file describes is affected.');
    const table = byId('git-conflict-table')!;
    expect(Array.from(table.querySelectorAll('th')).map(text)).toEqual(['Field', 'Mine (feature/orders-v2)', 'Theirs (origin/main)', 'Keep']);
    expect(allById('git-conflict-field').map((r) => r.dataset.field)).toEqual(['url', 'headers.Idempotency-Key', 'body.currency', 'settings.timeout']);
    expect(text(row('url'))).toContain('{{baseUrl}}/v2/orders');
    expect(text(byId('git-conflict-absent', row('headers.Idempotency-Key')))).toBe('not set');
    expect(byId('git-conflict-absent', row('url'))).toBeNull();
    expect(text(table)).not.toContain('—');
    const seg = byId('git-keep', row('url'))!;
    expect(seg.classList.contains('seg')).toBe(true);
    expect(Array.from(seg.querySelectorAll('button')).map((b) => [b.dataset.testid, text(b), b.getAttribute('aria-pressed')])).toEqual([
      ['git-keep-mine', 'Mine', 'false'],
      ['git-keep-theirs', 'Theirs', 'false'],
    ]);
  });

  it('enables Mark Resolved only once every field has a side, then sends the sides kept', async () => {
    await openConflict();
    await waitFor(() => expect(allById('git-conflict-field')).toHaveLength(4));
    const resolved = () => byId('git-mark-resolved') as HTMLButtonElement;
    expect(resolved().disabled).toBe(true);
    await fireEvent.click(byId('git-keep-mine', row('url'))!);
    await fireEvent.click(byId('git-keep-mine', row('headers.Idempotency-Key'))!);
    await fireEvent.click(byId('git-keep-theirs', row('settings.timeout'))!);
    expect(resolved().disabled).toBe(true);
    await fireEvent.click(byId('git-keep-mine', row('body.currency'))!);
    await fireEvent.click(byId('git-keep-theirs', row('body.currency'))!);
    expect(byId('git-keep-theirs', row('body.currency'))!.getAttribute('aria-pressed')).toBe('true');
    expect(resolved().disabled).toBe(false);
    await fireEvent.click(resolved());
    await waitFor(() => expect(calls('git_resolve')).toHaveLength(1));
    expect(calls('git_resolve')[0]).toEqual({
      path: PATH,
      resolution: { type: 'fields', keep: { url: 'ours', 'headers.Idempotency-Key': 'ours', 'body.currency': 'theirs', 'settings.timeout': 'theirs' } },
    });
  });

  it('Use Mine and Use Theirs take one whole side', async () => {
    await openConflict();
    await waitFor(() => expect((byId('git-use-mine') as HTMLButtonElement).disabled).toBe(false));
    await fireEvent.click(byId('git-use-mine')!);
    await fireEvent.click(byId('git-use-theirs')!);
    await waitFor(() => expect(calls('git_resolve')).toHaveLength(2));
    expect(calls('git_resolve')).toEqual([
      { path: PATH, resolution: { type: 'ours' } },
      { path: PATH, resolution: { type: 'theirs' } },
    ]);
  });

  it('shows a non-request conflict as both texts, mine first, and Abort Merge aborts', async () => {
    await openConflict(conflict({ path: 'sendrook.yaml', fields: [], ours_text: 'name: Shop Mine\n', theirs_text: 'name: Shop Theirs\n' }));
    await waitFor(() => expect(byId('git-conflict-text')).not.toBeNull());
    const both = text(byId('git-conflict-text'));
    expect(both.indexOf('Shop Mine')).toBeGreaterThan(-1);
    expect(both.indexOf('Shop Mine')).toBeLessThan(both.indexOf('Shop Theirs'));
    expect(byId('git-conflict-table')).toBeNull();
    expect(byId('git-mark-resolved')).toBeNull();
    await fireEvent.click(byId('git-merge-abort')!);
    await waitFor(() => expect(calls('git_merge_abort')).toHaveLength(1));
  });

  it('offers no Abort Merge and no merge subtitle when no merge runs', async () => {
    mock();
    render(ConflictView, { path: PATH, repo: repo({ merging: null }) });
    await waitFor(() => expect(allById('git-conflict-field')).toHaveLength(4));
    expect(byId('git-merge-abort')).toBeNull();
    expect(byId('git-conflict-subtitle')).toBeNull();
  });

  it('renders Vietnamese labels while field keys, values and branch names stay as they are', async () => {
    setLang('vi');
    await openConflict();
    await waitFor(() => expect(allById('git-conflict-field')).toHaveLength(4));
    const head = text(byId('git-conflict-table')!.querySelector('thead'));
    expect(head).toContain('feature/orders-v2');
    expect(head).not.toContain('Mine');
    expect(text(byId('git-mark-resolved'))).not.toBe('Mark Resolved');
    expect(text(row('headers.Idempotency-Key'))).toContain('{{$uuid}}');
  });
});

describe('CommitList', () => {
  const commit = (short: string, summary: string, author: string, mine: boolean, ago: number): GitCommit => ({
    id: short.padEnd(40, '0'),
    short,
    summary,
    author,
    mine,
    time_ms: Date.now() - ago,
  });

  it('shows sha, summary, author or you, and the age', () => {
    render(CommitList, {
      commits: [
        commit('9de62d2', 'chore: rename staging host', 'an', false, 2 * HOUR),
        commit('f690551', 'feat: orders v2 requests', 'Ada', true, 5 * HOUR),
        commit('5c70b64', 'docs: Users API overview', 'minh', false, 24 * HOUR),
      ],
    });
    expect(text(document.body)).toContain('Recent commits');
    expect(allById('git-log-row').map(text)).toEqual([
      '9de62d2 chore: rename staging host an · 2h',
      'f690551 feat: orders v2 requests you · 5h',
      '5c70b64 docs: Users API overview minh · 1d',
    ]);
  });

  it('shows nothing without commits', () => {
    render(CommitList, { commits: [] });
    expect(text(document.body)).toBe('');
  });
});
