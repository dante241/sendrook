// The Docs Preview over the `SpecDoc` of `PETS_V1`: title, version and Markdown description (HTML
// filtered), server, the `pets` tag with its three operations, parameters and responses, Show in Editor
// back to the operation's line, a new `spec_doc` 300 ms after the text changed, and the unavailable state.
//
// | Clause      | Tests |
// | AC-29.a–h   | ac29_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, describe, expect, it } from 'vitest';
import { current } from '../../../src/lib/stores/apidesign';
import {
  USERS_TEXT,
  all,
  calls,
  closeApiDesign,
  cursorAt,
  editorReady,
  errorInfo,
  find,
  one,
  openApiDesign,
  petsDoc,
  segment,
  settle,
  text,
  tr,
  type ApiDesignOptions,
} from './helpers';

afterEach(closeApiDesign);

async function openDocs(opts: ApiDesignOptions = {}): Promise<HTMLElement> {
  await openApiDesign(opts);
  await editorReady();
  await fireEvent.click(segment('apidesign-view', 'apidesign-view-docs'));
  return find('spec-docs');
}

const opOf = (key: string) => all('spec-doc-op').find((o) => o.dataset.key === key)!;

describe('AC-29 Docs Preview', () => {
  it('ac29_a_docs_preview_shows_spec_docs_and_calls_spec_doc_with_the_text', async () => {
    await openDocs();
    await waitFor(() => expect(calls('spec_doc')).toContainEqual({ text: USERS_TEXT }));
    expect(one('spec-editor')).toBeNull();
  });

  it('ac29_b_title_version_and_markdown_description', async () => {
    const docs = await openDocs();
    await waitFor(() => expect(text(one('spec-doc-title'))).toContain('Pets API'));
    expect(text(docs)).toContain('1.0.0');
    await waitFor(() => expect(Array.from(docs.querySelectorAll('strong')).map((s) => text(s))).toContain('demo'));
  });

  it('ac29_c_html_in_the_description_is_filtered', async () => {
    const docs = await openDocs({
      handlers: { spec_doc: () => petsDoc({ description: 'Pets <script>alert(1)</script> of the **demo** store.' }) },
    });
    await waitFor(() => expect(Array.from(docs.querySelectorAll('strong')).map((s) => text(s))).toContain('demo'));
    expect(docs.querySelector('script')).toBeNull();
  });

  it('ac29_d_server_tag_and_three_operations_with_method_path_summary', async () => {
    await openDocs();
    await waitFor(() => expect(all('spec-doc-op')).toHaveLength(3));
    expect(text(one('spec-doc-server'))).toContain('https://pets.example.test/v1');
    expect(text(one('spec-doc-tag'))).toContain('pets');
    const ops: [string, string, string, string][] = [
      ['GET /pets', 'GET', '/pets', 'List pets'],
      ['POST /pets', 'POST', '/pets', 'Create pet'],
      ['GET /pets/{id}', 'GET', '/pets/{id}', 'Get pet'],
    ];
    for (const [key, method, path, summary] of ops) {
      const o = opOf(key);
      expect(o, key).toBeDefined();
      expect(o.querySelector(`[title="${method}"]`), `${key} method badge`).not.toBeNull();
      expect(text(o)).toContain(path);
      expect(text(o)).toContain(summary);
    }
  });

  it('ac29_e_parameters_and_responses_tables', async () => {
    await openDocs();
    await waitFor(() => expect(all('spec-doc-op')).toHaveLength(3));
    const list = opOf('GET /pets');
    const limit = Array.from(list.querySelectorAll<HTMLTableRowElement>('[data-testid="spec-doc-param"] tbody tr'))[0];
    const cells = Array.from(limit.cells).map((c) => text(c));
    expect(cells.slice(0, 3)).toEqual(['limit', 'query', 'integer']);
    const id = Array.from(opOf('GET /pets/{id}').querySelectorAll<HTMLTableRowElement>('[data-testid="spec-doc-param"] tbody tr'))[0];
    expect(text(id.cells[3]), 'required differs from the required id').not.toBe(cells[3]);
    const response = list.querySelector('[data-testid="spec-doc-response"]');
    expect(text(response)).toContain('200');
    expect(text(list)).toContain('Rex');
  });

  it('ac29_f_show_in_editor_returns_to_the_editor_at_the_operation_line', async () => {
    await openDocs();
    await waitFor(() => expect(all('spec-doc-op')).toHaveLength(3));
    await fireEvent.click(opOf('GET /pets').querySelector<HTMLElement>('[data-testid="spec-doc-show"]')!);
    await find('spec-editor');
    expect(one('spec-docs')).toBeNull();
    await editorReady();
    await waitFor(() => expect(cursorAt().line).toBe(13));
  });

  it('ac29_g_a_text_change_while_in_docs_calls_spec_doc_again_after_300_ms', async () => {
    await openDocs();
    await waitFor(() => expect(calls('spec_doc')).toHaveLength(1));
    const now = get(current)!;
    current.set({ ...now, text: `${now.text}# more\n` });
    await settle(150);
    expect(calls('spec_doc')).toHaveLength(1);
    await waitFor(() => expect(calls('spec_doc')).toHaveLength(2), { timeout: 1000 });
    expect(calls('spec_doc')[1]).toEqual({ text: `${USERS_TEXT}# more\n` });
  });

  it('ac29_h_a_spec_doc_error_shows_the_unavailable_state', async () => {
    await openDocs({
      handlers: {
        spec_doc: () => {
          throw errorInfo('spec.syntax', { line: '3', column: '1' });
        },
      },
    });
    const empty = await find('spec-doc-empty');
    expect(text(empty)).toContain(tr('en', 'apidesign-docs-unavailable'));
  });
});
