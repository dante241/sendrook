// The assertions card's verdict column: each row's dry-run result sits on its own row (results are 1:1 with
// the rows), a failing row shows the Fail pill and a row the dry run did not evaluate (a response time check,
// a disabled row) shows a muted "Not evaluated" instead of a pill.

import { cleanup, render } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { AiArtifact_Serialize } from '../../bindings';
import { setLang } from '../../i18n';
import ArtifactCard from './ArtifactCard.svelte';

const result = (name: string, passed: boolean) => ({ name, passed, error: passed ? null : 'no match', source: 'assertion' as const, owner: 'Post JSON', elapsed_us: 100 });

const artifact: AiArtifact_Serialize = {
  kind: 'assertions',
  raw: '[]',
  copy_text: '[]',
  request: null,
  assertions: [
    { target: { kind: 'status' }, op: 'eq', expected: '200' },
    { target: { kind: 'response_time' }, op: 'lt', expected: '500' },
    { target: { kind: 'json_path', path: '$.email' }, op: 'matches', expected: '.+@.+' },
  ],
  results: [result('Status == 200', true), null, result('$.email matches .+@.+', false)],
  script: null,
  problems: [],
} as AiArtifact_Serialize;

afterEach(() => {
  cleanup();
  setLang('en');
});

function verdicts() {
  return [...document.querySelectorAll<HTMLElement>('[data-testid="assistant-artifact-row"]')].map((row) => {
    const cell = row.children[2] as HTMLElement;
    const expected = cell.querySelector('[data-testid="assistant-artifact-expected"]')!.textContent!;
    const verdict = cell.textContent!.replace(expected, '').trim();
    return { passed: row.dataset.passed, pill: cell.querySelector('.st') !== null, text: verdict };
  });
}

describe('ArtifactCard verdicts', () => {
  it.each([
    ['en', 'Pass', 'Fail', 'Not evaluated'],
    ['vi', 'Đạt', 'Không đạt', 'Chưa đánh giá'],
  ])('pairs each result with its row; a null result is "Not evaluated" without a pill (%s)', (lang, pass, fail, none) => {
    setLang(lang);
    render(ArtifactCard, { props: { artifact, requestId: null } });
    expect(verdicts()).toEqual([
      { passed: 'true', pill: true, text: pass },
      { passed: undefined, pill: false, text: none },
      { passed: 'false', pill: true, text: fail },
    ]);
    const unchecked = document.querySelector<HTMLElement>('[data-testid="assistant-artifact-unchecked"]')!;
    expect(unchecked.title).toBe(none);
  });
});
