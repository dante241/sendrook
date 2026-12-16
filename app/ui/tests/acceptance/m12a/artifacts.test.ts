// Artifact cards of a finished answer. The assertions card shows one row per assertion (target · op ·
// expected) with a pass/fail pill and `data-passed`; Add to Request appends the rows to the request's
// assertions in one `request_edit`. Copy in each card puts that artifact's `copy_text` on the clipboard.
// The request card opens the request as an unsaved draft in a new tab and never sends it. The test card
// appends its code to the post-response script. An artifact with problems shows the translated problem and
// the raw text, and no apply button.
//
// | Clause  | Tests |
// | AC-26.a | ac26_a_* |
// | AC-26.b | ac26_b_* |
// | AC-26.c | ac26_c_* |
// | AC-26.d | ac26_d_* |
// | AC-26.e | ac26_e_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { tabs } from '../harness';
import {
  ASSERTIONS_COPY,
  NEW_ASSERTIONS,
  OLD_ASSERTION,
  OLD_SCRIPT,
  POST_JSON,
  TEST_CODE,
  UUID_CURL,
  aiResult,
  all,
  answered,
  arg,
  assertionsArtifact,
  callCount,
  callsOf,
  card,
  clipboard,
  closeAll,
  codeText,
  find,
  lastCall,
  one,
  requestArtifact,
  settle,
  testArtifact,
  text,
  tr,
  openMain,
} from './helpers';

afterEach(closeAll);

const ALL_KINDS = () => aiResult([assertionsArtifact(), requestArtifact(), testArtifact()]);

describe('AC-26.a assertions card', () => {
  it('ac26_a_three_rows_with_pass_pills', async () => {
    await openMain();
    await answered();
    const c = await card('assertions');
    const rows = all('assistant-artifact-row', c);
    expect(rows).toHaveLength(3);
    expect(rows.map((r) => r.dataset.passed)).toEqual(['true', 'true', 'true']);
    for (const r of rows) expect(text(r)).toContain(tr('en', 'assistant-check-pass'));
    expect(text(rows[1])).toContain('$.json.email');
    expect(text(rows[1])).toContain('.+@.+');
    expect(text(rows[2])).toContain('$.json.roles');
    expect(text(rows[2])).toContain('admin');
  });

  it('ac26_a_failing_row_is_marked_failed', async () => {
    await openMain();
    const art = assertionsArtifact();
    art.results = [art.results[0], { ...art.results[1], passed: false, error: 'no match' }, art.results[2]];
    await answered(aiResult([art]));
    const rows = all('assistant-artifact-row', await card('assertions'));
    expect(rows.map((r) => r.dataset.passed)).toEqual(['true', 'false', 'true']);
    expect(text(rows[1])).toContain(tr('en', 'assistant-check-fail'));
  });

  it('ac26_a_add_to_request_appends_the_rows_in_one_edit', async () => {
    await openMain();
    await answered();
    const add = await find('assistant-artifact-add', await card('assertions'));
    expect(text(add)).toBe(tr('en', 'assistant-add-request'));
    await fireEvent.click(add);
    await waitFor(() => expect(callsOf('request_edit').filter((c) => c.edit?.Assertions)).toHaveLength(1));
    const edit = callsOf('request_edit').find((c) => c.edit?.Assertions)!;
    expect(edit.id).toBe(POST_JSON);
    expect(edit.edit.Assertions).toEqual([OLD_ASSERTION, ...NEW_ASSERTIONS]);
  });
});

describe('AC-26.b copy', () => {
  it('ac26_b_copy_in_each_card_copies_its_copy_text', async () => {
    await openMain();
    await answered(ALL_KINDS());
    const expected: Record<string, string> = { assertions: ASSERTIONS_COPY, request: UUID_CURL, test: TEST_CODE };
    for (const kind of ['assertions', 'request', 'test'] as const) {
      clipboard.writeText.mockClear();
      const copy = await find('assistant-artifact-copy', await card(kind));
      expect(text(copy)).toBe(tr('en', 'assistant-copy'));
      await fireEvent.click(copy);
      await waitFor(() => expect(clipboard.writeText).toHaveBeenCalledTimes(1));
      expect(clipboard.writeText.mock.calls[0][0], kind).toBe(expected[kind]);
    }
  });
});

describe('AC-26.c request card', () => {
  it('ac26_c_open_as_draft_opens_a_new_tab_and_never_sends', async () => {
    await openMain();
    const sendsBefore = callCount('request_send');
    const tabsBefore = tabs().length;
    await answered(ALL_KINDS());
    const open = await find('assistant-artifact-open', await card('request'));
    expect(text(open)).toBe(tr('en', 'assistant-open-draft'));
    await fireEvent.click(open);
    await waitFor(() => expect(callCount('ai_open_request')).toBe(1));
    expect(arg(lastCall('ai_open_request'), 'request')).toEqual(requestArtifact().request);
    expect('parent' in lastCall('ai_open_request')).toBe(true);
    await waitFor(() => expect(tabs().length).toBe(tabsBefore + 1));
    await waitFor(() => expect(tabs().some((t) => text(t).includes('GET uuid'))).toBe(true));
    await settle(100);
    expect(callCount('request_send')).toBe(sendsBefore);
  });
});

describe('AC-26.d test card', () => {
  it('ac26_d_add_to_tests_appends_to_the_post_response_script', async () => {
    await openMain();
    await answered(ALL_KINDS());
    const add = await find('assistant-artifact-add-tests', await card('test'));
    expect(text(add)).toBe(tr('en', 'assistant-add-tests'));
    await fireEvent.click(add);
    await waitFor(() => expect(callsOf('request_edit').filter((c) => c.edit?.Scripts)).toHaveLength(1));
    const edit = callsOf('request_edit').find((c) => c.edit?.Scripts)!;
    expect(edit.id).toBe(POST_JSON);
    expect(edit.edit.Scripts).toEqual({ pre_request: '', post_response: `${OLD_SCRIPT}\n${TEST_CODE}` });
  });
});

describe('AC-26.e problems', () => {
  it('ac26_e_problem_shows_translation_and_raw_without_apply_buttons', async () => {
    await openMain();
    const raw = '```sendrook-assertions\n[{"target": oops}]\n```';
    const problem = { code: 'ai.invalid_output', args: { kind: 'assertions', reason: 'json' }, message: 'The suggested assertions could not be used (json).' };
    await answered(aiResult([assertionsArtifact({ raw, assertions: [], results: [], problems: [problem] })]));
    const c = await card('assertions');
    const p = await find('assistant-artifact-problem', c);
    expect(text(p)).toContain(codeText('en', 'ai.invalid_output', { kind: 'assertions', reason: 'json' }));
    expect(c.textContent).toContain('[{"target": oops}]');
    for (const id of ['assistant-artifact-add', 'assistant-artifact-open', 'assistant-artifact-add-tests']) expect(one(id, c), id).toBeNull();
  });

  it('ac26_e_request_with_problems_has_no_open_button', async () => {
    await openMain();
    const problem = { code: 'ai.invalid_output', args: { kind: 'request', reason: 'curl' }, message: 'The suggested request could not be used (curl).' };
    await answered(aiResult([requestArtifact({ request: null, problems: [problem] })]));
    const c = await card('request');
    expect(text(await find('assistant-artifact-problem', c))).toContain(codeText('en', 'ai.invalid_output', { kind: 'request', reason: 'curl' }));
    expect(one('assistant-artifact-open', c)).toBeNull();
  });
});
