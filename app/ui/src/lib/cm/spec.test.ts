// Language support of the spec editor: YAML or JSON by file name, the engine's lint 300 ms after the last
// edit with answers about an older text dropped, and the problems drawn in the line-number column.
//
// Clause → test:
//   AC-25.a language by file name       ac25_a_*
//   AC-27.a lint debounce               ac27_a_*
//   AC-27.b stale answers dropped       ac27_b_*
//   AC-27.c line-number markers         ac27_c_*
//   AC-27.d line classes                ac27_d_*

import { language } from '@codemirror/language';
import type { EditorView } from '@codemirror/view';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SpecLint_Serialize, SpecProblem } from '../bindings';
import { calls, mockCommands } from '../../test/ipc-mock';
import { createEditor } from './index';
import { LINT_DELAY_MS, offsetOf, specExtensions, specKind } from './spec';

/** The artboard text of the GUI fixture (17 lines). */
const ARTBOARD = [
  'openapi: 3.1.0',
  'info:',
  '  title: Users API',
  '  version: 1.4.0',
  'paths:',
  '  /users:',
  '    get:',
  '      summary: list users',
  '      responses:',
  "        '200':",
  "          $ref: '#/components/responses/UserList'",
  '  /users/{id}:',
  '    delete:',
  '      responses: {}',
  'components:',
  '  responses:',
  '    UserList:',
].join('\n');

function problem(severity: SpecProblem['severity'], line: number, column: number, code: string): SpecProblem {
  return { rule: code, code, severity, path: [], line, column, end_line: line, end_column: column + 7, args: {}, message: code };
}

/** The GUI fixture's lint: warnings on lines 8 and 17, an error on line 14, plus a hint (no marker). */
const FIXTURE_LINT: SpecLint_Serialize = {
  version: '3.1.0',
  paths: 4,
  operations: 5,
  errors: 1,
  warnings: 2,
  hints: 1,
  problems: [
    problem('hint', 3, 3, 'spec.info_description'),
    problem('warning', 8, 7, 'spec.summary_lowercase'),
    problem('error', 14, 7, 'spec.operation_no_responses'),
    problem('warning', 17, 5, 'spec.response_no_description'),
  ],
};

const views: EditorView[] = [];
const onLint = vi.fn();
const onSelect = vi.fn();

async function editor(doc: string, path = 'specs/users.openapi.yaml'): Promise<EditorView> {
  const parent = document.createElement('div');
  document.body.append(parent);
  const extensions = await specExtensions(specKind(path), { onLint, onSelect });
  const view = createEditor({ parent, doc, lang: 'text', extensions: [extensions] });
  views.push(view);
  return view;
}

const markers = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="spec-gutter-marker"]'));
const lineEl = (view: EditorView, n: number) => view.contentDOM.querySelectorAll<HTMLElement>('.cm-line')[n - 1];

function type(view: EditorView, text: string) {
  view.dispatch({ changes: { from: view.state.doc.length, insert: text } });
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] });
  onLint.mockReset();
  onSelect.mockReset();
});

afterEach(() => {
  for (const view of views.splice(0)) view.destroy();
  document.body.innerHTML = '';
  vi.useRealTimers();
});

describe('ac25 spec language', () => {
  it('ac25_a_yaml_for_yaml_and_yml_json_for_json', async () => {
    mockCommands({ spec_lint: () => FIXTURE_LINT });
    expect(specKind('specs/a.yaml')).toBe('yaml');
    expect(specKind('specs/a.YML')).toBe('yaml');
    expect(specKind('specs/a.json')).toBe('json');
    const yaml = await editor(ARTBOARD, 'specs/a.yml');
    expect(yaml.state.facet(language)?.name).toBe('yaml');
    const json = await editor('{"openapi": "3.1.0"}', 'specs/a.json');
    expect(json.state.facet(language)?.name).toBe('json');
  });
});

describe('ac27 spec lint', () => {
  it('ac27_a_lints_300_ms_after_the_last_edit_once', async () => {
    mockCommands({ spec_lint: () => FIXTURE_LINT });
    const view = await editor(ARTBOARD);
    await vi.advanceTimersByTimeAsync(LINT_DELAY_MS * 2);
    const first = calls('spec_lint').length;
    expect(first).toBe(1);
    for (const ch of 'abcde') {
      type(view, ch);
      await vi.advanceTimersByTimeAsync(50);
    }
    await vi.advanceTimersByTimeAsync(LINT_DELAY_MS - 60);
    expect(calls('spec_lint').length).toBe(first);
    await vi.advanceTimersByTimeAsync(LINT_DELAY_MS);
    expect(calls('spec_lint')).toEqual([{ text: ARTBOARD }, { text: `${ARTBOARD}abcde` }]);
    expect(onLint).toHaveBeenLastCalledWith(FIXTURE_LINT);
  });

  it('ac27_b_an_older_answer_arriving_last_is_dropped', async () => {
    const answers: ((lint: SpecLint_Serialize) => void)[] = [];
    mockCommands({ spec_lint: () => new Promise((resolve) => answers.push(resolve)) });
    const view = await editor(ARTBOARD);
    await vi.advanceTimersByTimeAsync(LINT_DELAY_MS * 2);
    type(view, '\n');
    await vi.advanceTimersByTimeAsync(LINT_DELAY_MS * 2);
    expect(answers).toHaveLength(2);
    const newer: SpecLint_Serialize = { ...FIXTURE_LINT, errors: 0, warnings: 1, problems: [problem('warning', 8, 7, 'spec.summary_lowercase')] };
    answers[1]!(newer);
    await vi.advanceTimersByTimeAsync(0);
    answers[0]!(FIXTURE_LINT);
    await vi.advanceTimersByTimeAsync(0);
    expect(onLint.mock.calls).toEqual([[newer]]);
    expect(markers().map((m) => m.dataset.line)).toEqual(['8']);
  });

  it('ac27_c_markers_replace_the_numbers_of_lines_with_problems', async () => {
    mockCommands({ spec_lint: () => FIXTURE_LINT });
    await editor(ARTBOARD);
    await vi.advanceTimersByTimeAsync(LINT_DELAY_MS * 2);
    expect(markers().map((m) => [m.dataset.severity, m.dataset.line, m.textContent])).toEqual([
      ['warning', '8', '▲ 8'],
      ['error', '14', '● 14'],
      ['warning', '17', '▲ 17'],
    ]);
    // The other lines keep their numbers; line 3 (a hint only) too.
    const numbers = Array.from(document.querySelectorAll('.cm-lineNumbers .cm-gutterElement')).map((e) => e.textContent);
    expect(numbers).toContain('3');
    expect(numbers).not.toContain('14');
    markers()[1]!.click();
    expect(onSelect).toHaveBeenCalledWith(FIXTURE_LINT.problems[2]);
  });

  it('ac27_d_problem_lines_carry_their_severity_class', async () => {
    mockCommands({ spec_lint: () => FIXTURE_LINT });
    const view = await editor(ARTBOARD);
    await vi.advanceTimersByTimeAsync(LINT_DELAY_MS * 2);
    expect(lineEl(view, 14)!.classList.contains('cm-spec-line-error')).toBe(true);
    expect(lineEl(view, 8)!.classList.contains('cm-spec-line-warning')).toBe(true);
    expect(lineEl(view, 17)!.classList.contains('cm-spec-line-warning')).toBe(true);
    expect(view.contentDOM.querySelectorAll('.cm-spec-line-error, .cm-spec-line-warning')).toHaveLength(3);
  });

  it('ac27_d_a_problem_column_maps_to_the_offset_in_its_line', async () => {
    mockCommands({ spec_lint: () => FIXTURE_LINT });
    const view = await editor(ARTBOARD);
    const line = view.state.doc.line(14);
    expect(offsetOf(view.state.doc, 14, 7)).toBe(line.from + 6);
    expect(view.state.sliceDoc(offsetOf(view.state.doc, 14, 7), line.to)).toBe('responses: {}');
    // Past the end of the line or the document stays inside it.
    expect(offsetOf(view.state.doc, 14, 999)).toBe(line.to);
    expect(offsetOf(view.state.doc, 99, 1)).toBe(view.state.doc.line(17).from);
  });
});
