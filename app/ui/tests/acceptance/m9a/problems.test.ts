// The Problems panel over the fixture GUI's lint: the All / Errors filter with counts, rows errors first
// then by line with message and mono location, severity glyphs with text for screen readers, the first
// row selected, click / Enter / arrows / gutter markers moving the selection and the editor's cursor, no
// problems and long messages.
//
// | Clause      | Tests |
// | AC-28.a–h   | ac28_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  all,
  closeApiDesign,
  cursorAt,
  editorReady,
  find,
  markers,
  one,
  openApiDesign,
  problem,
  segment,
  specLint,
  text,
  tr,
  type ApiDesignOptions,
} from './helpers';

afterEach(closeApiDesign);

const problemRows = () => all('spec-problem');
const selectedLines = () => problemRows().filter((r) => r.getAttribute('aria-selected') === 'true').map((r) => r.dataset.line);
const table = () => one('spec-problems')!.querySelector<HTMLElement>('table[data-table]')!;

async function openProblems(opts: ApiDesignOptions = {}) {
  await openApiDesign(opts);
  await editorReady();
  await find('spec-problems');
  await waitFor(() => expect(problemRows().length).toBeGreaterThan(0));
}

describe('AC-28 Problems panel', () => {
  it('ac28_a_filter_is_a_segmented_all_3_errors_1', async () => {
    await openProblems();
    const panel = one('spec-problems')!;
    expect(text(panel)).toContain(tr('en', 'apidesign-problems'));
    const filter = one('spec-problems-filter')!;
    expect(filter.getAttribute('role')).toBe('group');
    const buttons = Array.from(filter.querySelectorAll('button')).map((b) => text(b));
    expect(buttons).toHaveLength(2);
    expect(buttons[0]).toMatch(/^All\s*3$/);
    expect(buttons[1]).toMatch(/^Errors\s*1$/);
  });

  it('ac28_b_rows_errors_first_then_by_line_with_message_and_location', async () => {
    await openProblems();
    expect(table()).not.toBeNull();
    const got = problemRows().map((r) => ({
      severity: r.dataset.severity,
      line: r.dataset.line,
      code: r.dataset.code,
      location: text(r.querySelector('[data-testid="spec-problem-path"]')),
    }));
    expect(got).toEqual([
      { severity: 'error', line: '14', code: 'spec.operation_no_responses', location: 'paths./users/{id}.delete · line 14' },
      { severity: 'warning', line: '8', code: 'spec.summary_lowercase', location: 'paths./users.get.summary · line 8' },
      { severity: 'warning', line: '17', code: 'spec.response_no_description', location: 'components.responses.UserList · line 17' },
    ]);
    expect(text(problemRows()[0])).toContain('Operation must define at least one response');
    expect(text(problemRows()[1])).toContain('Summary should start with a capital letter');
    expect(text(problemRows()[2])).toContain('Response is missing a description');
  });

  it('ac28_b_hints_come_after_warnings', async () => {
    await openProblems({
      handlers: {
        spec_lint: () => {
          const l = specLint();
          return { ...l, hints: 1, problems: [problem({ severity: 'hint', code: 'spec.tag_undefined', args: { tag: 'x' }, line: 2 }), ...l.problems] };
        },
      },
    });
    await waitFor(() => expect(problemRows()).toHaveLength(4));
    expect(problemRows().map((r) => r.dataset.severity)).toEqual(['error', 'warning', 'warning', 'hint']);
  });

  it('ac28_c_severity_glyphs_carry_text_for_screen_readers', async () => {
    await openProblems();
    const [error, warning] = problemRows();
    expect(text(error)).toContain(tr('en', 'apidesign-problem-error'));
    expect(text(warning)).toContain(tr('en', 'apidesign-problem-warning'));
  });

  it('ac28_d_first_row_is_selected_and_click_or_enter_moves_the_cursor', async () => {
    await openProblems();
    expect(selectedLines()).toEqual(['14']);
    await fireEvent.click(problemRows()[2]);
    await waitFor(() => expect(cursorAt()).toEqual({ line: 17, column: 5 }));
    expect(selectedLines()).toEqual(['17']);
    await fireEvent.click(problemRows()[0]);
    await waitFor(() => expect(cursorAt()).toEqual({ line: 14, column: 7 }));
    await fireEvent.keyDown(table(), { key: 'ArrowDown' });
    await waitFor(() => expect(selectedLines()).toEqual(['8']));
    await fireEvent.keyDown(table(), { key: 'Enter' });
    await waitFor(() => expect(cursorAt()).toEqual({ line: 8, column: 7 }));
  });

  it('ac28_e_arrows_move_the_selected_row', async () => {
    await openProblems();
    await fireEvent.keyDown(table(), { key: 'ArrowDown' });
    await waitFor(() => expect(selectedLines()).toEqual(['8']));
    await fireEvent.keyDown(table(), { key: 'ArrowDown' });
    await waitFor(() => expect(selectedLines()).toEqual(['17']));
    await fireEvent.keyDown(table(), { key: 'ArrowUp' });
    await waitFor(() => expect(selectedLines()).toEqual(['8']));
  });

  it('ac28_f_clicking_the_gutter_marker_of_line_17_selects_its_row', async () => {
    await openProblems();
    await waitFor(() => expect(markers()).toHaveLength(3));
    const marker = markers().find((m) => m.dataset.line === '17')!;
    await fireEvent.mouseDown(marker);
    await fireEvent.click(marker);
    await waitFor(() => expect(selectedLines()).toEqual(['17']));
  });

  it('ac28_g_errors_shows_only_the_error_row', async () => {
    await openProblems();
    await fireEvent.click(segment('spec-problems-filter', 'apidesign-problems-errors'));
    await waitFor(() => expect(problemRows()).toHaveLength(1));
    expect(problemRows()[0].dataset.severity).toBe('error');
  });

  it('ac28_h_no_problems_says_so', async () => {
    await openApiDesign({ handlers: { spec_lint: () => specLint({ errors: 0, warnings: 0, problems: [] }) } });
    await editorReady();
    const panel = await find('spec-problems');
    await waitFor(() => expect(text(panel)).toContain(tr('en', 'apidesign-problems-none')));
    expect(problemRows()).toEqual([]);
  });

  it('ac28_h_a_300_character_message_is_cut_with_a_title', async () => {
    const ref = `#/components/schemas/${'x'.repeat(300)}`;
    await openProblems({
      handlers: {
        spec_lint: () => specLint({ errors: 0, warnings: 1, problems: [problem({ code: 'spec.ref_missing', args: { ref }, line: 11, column: 11 })] }),
      },
    });
    const message = tr('en', 'spec-ref_missing', { ref });
    expect(message.length).toBeGreaterThan(300);
    const row = problemRows()[0];
    const titled = Array.from(row.querySelectorAll<HTMLElement>('[title]')).map((el) => el.title);
    expect(titled).toContain(message);
  });
});
