// The Problems panel (AC-28): the open spec's lint as a table, errors first then warnings then hints,
// each kind by line; All / Errors filter with counts; a severity glyph with screen-reader text; the
// first row selected; a click or Enter reveals the problem in the editor; arrows move the selection;
// a gutter marker selects its row; no problems and a long message.

import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { SpecLint_Serialize, SpecProblem } from '../../bindings';
import { setLang } from '../../i18n';
import { lint, revealed, selectedProblem } from '../../stores/apidesign';
import SpecProblems from './SpecProblems.svelte';

// The GUI fixture's lint, in the engine's order (by line).
const SUMMARY: SpecProblem = {
  rule: 'summary-capital',
  code: 'spec.summary_lowercase',
  severity: 'warning',
  path: ['paths', '/users', 'get', 'summary'],
  line: 8,
  column: 7,
  end_line: 8,
  end_column: 14,
  args: { operation: 'GET /users' },
  message: 'Summary should start with a capital letter',
};
const NO_RESPONSES: SpecProblem = {
  rule: 'operation-responses',
  code: 'spec.operation_no_responses',
  severity: 'error',
  path: ['paths', '/users/{id}', 'delete'],
  line: 14,
  column: 7,
  end_line: 14,
  end_column: 16,
  args: { operation: 'DELETE /users/{id}' },
  message: 'Operation must define at least one response',
};
const NO_DESCRIPTION: SpecProblem = {
  rule: 'response-description',
  code: 'spec.response_no_description',
  severity: 'warning',
  path: ['components', 'responses', 'UserList'],
  line: 17,
  column: 5,
  end_line: 17,
  end_column: 13,
  args: {},
  message: 'Response is missing a description',
};

function fixtureLint(problems: SpecProblem[] = [SUMMARY, NO_RESPONSES, NO_DESCRIPTION]): SpecLint_Serialize {
  const count = (s: string) => problems.filter((p) => p.severity === s).length;
  return { version: '3.1.0', paths: 4, operations: 5, errors: count('error'), warnings: count('warning'), hints: count('hint'), problems };
}

const byTestId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="spec-problem"]'));
const textOf = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const selectedLines = () => rows().filter((r) => r.getAttribute('aria-selected') === 'true').map((r) => r.dataset.line);
const table = () => document.querySelector<HTMLElement>('[data-testid="spec-problems"] table[data-table]')!;
const filterButton = (label: string) =>
  Array.from(byTestId('spec-problems-filter')!.querySelectorAll('button')).find((b) => textOf(b).startsWith(label))!;

beforeEach(() => {
  setLang('en');
  lint.set(fixtureLint());
  selectedProblem.set(null);
  revealed.set(null);
});

afterEach(() => {
  cleanup();
});

describe('Problems panel', () => {
  it('shows the Problems bar and the All / Errors filter with counts (AC-28.a)', () => {
    render(SpecProblems);
    const panel = byTestId('spec-problems')!;
    expect(textOf(panel.querySelector('.bar'))).toMatch(/^Problems/);
    const filter = byTestId('spec-problems-filter')!;
    expect(Array.from(filter.querySelectorAll('button')).map(textOf)).toEqual(['All 3', 'Errors 1']);
    expect(filterButton('All').getAttribute('aria-pressed')).toBe('true');
  });

  it('lists errors, then warnings, then hints, each by line, with the path and line (AC-28.b)', () => {
    const hint: SpecProblem = { ...SUMMARY, code: 'spec.info_no_description', severity: 'hint', path: ['info'], line: 2, column: 1, args: {} };
    lint.set(fixtureLint([hint, SUMMARY, NO_RESPONSES, NO_DESCRIPTION]));
    render(SpecProblems);
    expect(rows().map((r) => [r.dataset.severity, r.dataset.line, r.dataset.code])).toEqual([
      ['error', '14', 'spec.operation_no_responses'],
      ['warning', '8', 'spec.summary_lowercase'],
      ['warning', '17', 'spec.response_no_description'],
      ['hint', '2', 'spec.info_no_description'],
    ]);
    const [first, second, third] = rows();
    expect(textOf(first)).toContain('Operation must define at least one response');
    expect(textOf(second)).toContain('Summary should start with a capital letter');
    expect(textOf(third)).toContain('Response is missing a description');
    expect(rows().map((r) => textOf(r.querySelector('[data-testid="spec-problem-path"]')))).toEqual([
      'paths./users/{id}.delete · line 14',
      'paths./users.get.summary · line 8',
      'components.responses.UserList · line 17',
      'info · line 2',
    ]);
    expect(first.querySelector('[data-testid="spec-problem-path"]')!.classList.contains('mono')).toBe(true);
  });

  it('names each severity in text for screen readers, not by colour alone (AC-28.c)', () => {
    lint.set(fixtureLint([NO_RESPONSES, SUMMARY, { ...NO_DESCRIPTION, severity: 'hint' }]));
    render(SpecProblems);
    const spoken = rows().map((r) => textOf(r.querySelector('.visually-hidden')));
    expect(spoken).toEqual(['Error', 'Warning', 'Hint']);
    for (const r of rows()) expect(r.querySelector('.glyph')!.getAttribute('aria-hidden')).toBe('true');
  });

  it('selects the first row, and a click or Enter reveals the problem in the editor (AC-28.d)', async () => {
    render(SpecProblems);
    expect(selectedLines()).toEqual(['14']);
    expect(rows()[0].classList.contains('on')).toBe(true);

    await fireEvent.keyDown(table(), { key: 'Enter' });
    expect(get(revealed)).toEqual({ line: 14, column: 7 });

    await fireEvent.click(rows()[2]);
    expect(get(revealed)).toEqual({ line: 17, column: 5 });
    expect(selectedLines()).toEqual(['17']);
  });

  it('moves the selection with the arrow keys, stopping at the ends (AC-28.e)', async () => {
    render(SpecProblems);
    await fireEvent.keyDown(table(), { key: 'ArrowDown' });
    expect(selectedLines()).toEqual(['8']);
    await fireEvent.keyDown(table(), { key: 'ArrowDown' });
    await fireEvent.keyDown(table(), { key: 'ArrowDown' });
    expect(selectedLines()).toEqual(['17']);
    await fireEvent.keyDown(table(), { key: 'ArrowUp' });
    expect(selectedLines()).toEqual(['8']);
    expect(get(revealed)).toBeNull();
    await fireEvent.keyDown(table(), { key: 'Enter' });
    expect(get(revealed)).toEqual({ line: 8, column: 7 });
  });

  it('follows a gutter marker: the problem of line 17 selects its row (AC-28.f)', async () => {
    render(SpecProblems);
    // The gutter hands over its own copy of the problem.
    selectedProblem.set({ ...NO_DESCRIPTION, path: [...NO_DESCRIPTION.path] });
    await Promise.resolve();
    expect(selectedLines()).toEqual(['17']);
  });

  it('Errors shows only the error rows (AC-28.g)', async () => {
    render(SpecProblems);
    await fireEvent.click(filterButton('Errors'));
    expect(rows().map((r) => r.dataset.severity)).toEqual(['error']);
    expect(selectedLines()).toEqual(['14']);
    await fireEvent.click(filterButton('All'));
    expect(rows()).toHaveLength(3);
  });

  it('says there are no problems, and cuts a long message keeping it whole in the title (AC-28.h)', async () => {
    lint.set(fixtureLint([]));
    render(SpecProblems);
    expect(textOf(byTestId('spec-problems-none'))).toBe('No problems.');
    expect(rows()).toHaveLength(0);
    expect(Array.from(byTestId('spec-problems-filter')!.querySelectorAll('button')).map(textOf)).toEqual(['All 0', 'Errors 0']);

    const long = 'x'.repeat(300);
    lint.set(fixtureLint([{ ...NO_RESPONSES, code: 'spec.schema_invalid', args: { keyword: long }, message: long }]));
    await Promise.resolve();
    expect(byTestId('spec-problems-none')).toBeNull();
    const msg = rows()[0].querySelector<HTMLElement>('.msg')!;
    expect(msg.title).toContain(long);
    expect(textOf(msg)).toContain(long);
  });

  it('renders in Vietnamese with the user data untouched (AC-31.e)', () => {
    setLang('vi');
    render(SpecProblems);
    expect(textOf(byTestId('spec-problems')!.querySelector('.bar'))).toMatch(/^Vấn đề/);
    expect(Array.from(byTestId('spec-problems-filter')!.querySelectorAll('button')).map(textOf)).toEqual(['Tất cả 3', 'Lỗi 1']);
    expect(textOf(rows()[0].querySelector('[data-testid="spec-problem-path"]'))).toBe('paths./users/{id}.delete · dòng 14');
    expect(textOf(rows()[0].querySelector('.visually-hidden'))).toBe('Lỗi');
  });

  it('fills its column unless it shares it with the mock traffic, keeping the same rows either way', () => {
    render(SpecProblems);
    expect(byTestId('spec-problems')!.classList.contains('fit')).toBe(false);
    const grown = rows().map((r) => r.dataset.line);
    cleanup();

    render(SpecProblems, { props: { fit: true } });
    expect(byTestId('spec-problems')!.classList.contains('fit')).toBe(true);
    expect(rows().map((r) => r.dataset.line)).toEqual(grown);
    expect(byTestId('spec-problems')!.querySelector('.list table[data-table]')).not.toBeNull();
  });
});
