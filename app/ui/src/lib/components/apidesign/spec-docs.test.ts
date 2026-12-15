// The Docs Preview of the API Design window over the engine's `spec_doc` (AC-29): the toolbar's
// switch shows it and reads the open text (a), title, version and Markdown description (b) with
// foreign HTML dropped (c), server, tag and operations (d), parameter and response tables (e), "Show
// in Editor" back to the editor on the operation's line (f), a debounced re-read when the text
// changes (g) and the unavailable state when the engine refuses the text (h); vi labels around
// untranslated user data (AC-31).

import { cleanup, fireEvent, render, waitFor, within } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import ApiDesignWindow from '../../../ApiDesignWindow.svelte';
import type { DocOperation_Serialize, SpecDoc_Serialize, SpecText } from '../../bindings';
import { setLang } from '../../i18n';
import { current, lint, revealed, selectedProblem, specs, view } from '../../stores/apidesign';
import { notify } from '../../stores/notify';
import { userSettings } from '../../../test/app-backend';
import { calls, mockCommands } from '../../../test/ipc-mock';
import SpecDocs from './SpecDocs.svelte';

const PETS = 'specs/pets.yaml';
const TEXT = 'openapi: 3.0.3\ninfo:\n  title: Pets API\n';

type OpFields = Pick<DocOperation_Serialize, 'key' | 'method' | 'path' | 'summary' | 'line'>;

function op(patch: OpFields & Partial<DocOperation_Serialize>): DocOperation_Serialize {
  return { description: '', operation_id: '', deprecated: false, params: [], body: null, responses: [], ...patch };
}

/** The `SpecDoc` of `PETS_V1` (each operation on the line of its method key). */
function petsDoc(description = 'Pets of the **demo** store.'): SpecDoc_Serialize {
  return {
    title: 'Pets API',
    version: '1.0.0',
    description,
    servers: [{ url: 'https://pets.example.test/v1', description: '' }],
    tags: [
      {
        name: 'pets',
        description: 'Pet operations',
        operations: [
          op({
            key: 'GET /pets',
            method: 'GET',
            path: '/pets',
            summary: 'List pets',
            line: 13,
            params: [{ name: 'limit', location: 'query', required: false, schema: 'integer', description: '' }],
            responses: [{ status: '200', description: 'OK', media: 'application/json', example: '[{"id":1,"name":"Rex"}]' }],
          }),
          op({
            key: 'POST /pets',
            method: 'POST',
            path: '/pets',
            summary: 'Create pet',
            line: 28,
            body: { media: 'application/json', example: '{"name":"Rex"}' },
            responses: [{ status: '201', description: 'Created', media: '', example: '' }],
          }),
          op({
            key: 'GET /pets/{id}',
            method: 'GET',
            path: '/pets/{id}',
            summary: 'Get pet',
            line: 40,
            params: [{ name: 'id', location: 'path', required: true, schema: 'string', description: '' }],
            responses: [{ status: '200', description: 'OK', media: '', example: '' }],
          }),
        ],
      },
    ],
  };
}

const text = (body = TEXT): SpecText => ({ path: PETS, text: body, revision: 'r1' });
const byTestId = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const allByTestId = (id: string, root: ParentNode = document) =>
  Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const firstRow = (table: HTMLElement | null) => table!.querySelector<HTMLTableRowElement>('tbody tr')!;
const textOf = (el: Element | null | undefined) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Renders the preview over `current` = `body` with `spec_doc` answered by `answer`. */
async function openDocs(answer: (args: { text: string }) => unknown = () => petsDoc(), body = TEXT) {
  mockCommands({ spec_doc: answer } as never);
  current.set(text(body));
  view.set('docs');
  render(SpecDocs);
  await waitFor(() => expect(calls('spec_doc').length).toBe(1));
}

beforeEach(() => {
  setLang('en');
  notify.clear();
  specs.set([]);
  current.set(null);
  lint.set(null);
  view.set('editor');
  selectedProblem.set(null);
  revealed.set(null);
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, '', '/');
});

describe('Docs Preview', () => {
  it('ac29_a_the_view_switch_shows_the_preview_and_reads_the_open_text', async () => {
    mockCommands({
      app_info: () => ({
        version: '0',
        system_locale: 'en-US',
        settings_path: '/s',
        data_dir: '/d',
        data_dir_warnings: [],
        history_error: null,
        startup_ms: 1,
        settings_error: null,
        platform: 'macos',
        appearance: null,
      }),
      settings_get: () => ({ settings: userSettings('en'), revision: 0 }),
      'plugin:window|show': () => null,
      spec_list: () => [{ path: PETS, name: 'pets.yaml', version: '3.0.3', errors: 0, warnings: 0, revision: 'r1', collections: [] }],
      mock_server_list: () => [],
      mock_list: () => [],
      spec_read: () => text(),
      spec_lint: () => ({ version: '3.0.3', paths: 2, operations: 3, errors: 0, warnings: 0, hints: 0, problems: [] }),
      spec_doc: () => petsDoc(),
    } as never);
    window.history.replaceState(null, '', '/?view=apidesign');
    render(ApiDesignWindow);
    await waitFor(() => expect(calls('spec_read').length).toBe(1));
    expect(byTestId('spec-docs')).toBeNull();

    await fireEvent.click(within(byTestId('apidesign-view')!).getByText('Docs Preview'));

    await waitFor(() => expect(byTestId('spec-doc-title')).not.toBeNull());
    expect(byTestId('spec-docs')).not.toBeNull();
    expect(calls('spec_doc')).toEqual([{ text: TEXT }]);
  });

  it('ac29_b_title_version_and_markdown_description', async () => {
    await openDocs();
    await waitFor(() => expect(byTestId('spec-doc-title')).not.toBeNull());
    expect(textOf(byTestId('spec-doc-title'))).toContain('Pets API');
    expect(textOf(byTestId('spec-doc-title'))).toContain('1.0.0');
    await waitFor(() => expect(byTestId('spec-docs')!.querySelector('strong')?.textContent).toBe('demo'));
  });

  it('ac29_c_foreign_html_in_the_description_is_dropped', async () => {
    await openDocs(() => petsDoc('Hello <script>window.hacked = 1</script> **there**'));
    await waitFor(() => expect(byTestId('spec-docs')!.querySelector('strong')?.textContent).toBe('there'));
    expect(byTestId('spec-docs')!.querySelector('script')).toBeNull();
    expect((window as unknown as { hacked?: number }).hacked).toBeUndefined();
  });

  it('ac29_d_server_tag_and_operations_with_method_path_and_summary', async () => {
    await openDocs();
    await waitFor(() => expect(byTestId('spec-doc-tag')).not.toBeNull());
    expect(allByTestId('spec-doc-server').map(textOf)).toEqual(['https://pets.example.test/v1']);
    const tags = allByTestId('spec-doc-tag');
    expect(tags).toHaveLength(1);
    expect(tags[0].dataset.name).toBe('pets');
    expect(textOf(tags[0].querySelector('h2'))).toBe('pets');
    const ops = allByTestId('spec-doc-op', tags[0]);
    expect(ops.map((o) => o.dataset.key)).toEqual(['GET /pets', 'POST /pets', 'GET /pets/{id}']);
    for (const [el, method, path, summary] of [
      [ops[0], 'GET', '/pets', 'List pets'],
      [ops[1], 'POST', '/pets', 'Create pet'],
      [ops[2], 'GET', '/pets/{id}', 'Get pet'],
    ] as const) {
      expect(el.querySelector('.meth')?.getAttribute('title')).toBe(method);
      expect(textOf(el.querySelector('.path'))).toBe(path);
      expect(textOf(el.querySelector('.summary'))).toBe(summary);
    }
  });

  it('ac29_e_parameter_and_response_tables', async () => {
    await openDocs();
    await waitFor(() => expect(byTestId('spec-doc-param')).not.toBeNull());
    const list = allByTestId('spec-doc-op')[0];
    const param = firstRow(byTestId('spec-doc-param', list));
    expect(Array.from(param.cells, textOf)).toEqual(['limit', 'query', 'integer', 'No', '']);
    expect(param.dataset.required).toBe('false');
    const response = firstRow(byTestId('spec-doc-response', list));
    expect(textOf(response.cells[0])).toBe('200');
    expect(textOf(response.cells[1])).toBe('OK');
    expect(textOf(response.cells[3])).toBe('[{"id":1,"name":"Rex"}]');
  });

  it('ac29_f_show_in_editor_returns_to_the_editor_on_the_operation_line', async () => {
    await openDocs();
    await waitFor(() => expect(allByTestId('spec-doc-show')).toHaveLength(3));
    await fireEvent.click(allByTestId('spec-doc-show')[1]);
    expect(get(view)).toBe('editor');
    expect(get(revealed)).toEqual({ line: 28, column: 1 });
  });

  it('ac29_g_a_changed_text_is_read_again_300_ms_after_the_last_change', async () => {
    await openDocs((a) => petsDoc(a.text));
    current.set(text('openapi: 3.0.3\n# a\n'));
    await sleep(150);
    current.set(text('openapi: 3.0.3\n# ab\n'));
    await sleep(200);
    expect(calls('spec_doc')).toHaveLength(1);
    await waitFor(() => expect(calls('spec_doc')).toHaveLength(2));
    expect(calls('spec_doc')[1]).toEqual({ text: 'openapi: 3.0.3\n# ab\n' });
    await sleep(350);
    expect(calls('spec_doc')).toHaveLength(2);
  });

  it('ac29_h_a_refused_text_shows_the_unavailable_state', async () => {
    await openDocs(() => {
      throw { code: 'spec.parse', message: 'bad yaml', detail: {} };
    });
    await waitFor(() => expect(byTestId('spec-doc-empty')).not.toBeNull());
    expect(textOf(byTestId('spec-doc-empty'))).toBe('The spec cannot be previewed until it parses.');
    expect(byTestId('spec-doc-title')).toBeNull();
  });

  it('ac31_vi_labels_around_untranslated_user_data', async () => {
    setLang('vi');
    await openDocs();
    await waitFor(() => expect(allByTestId('spec-doc-show')).toHaveLength(3));
    expect(textOf(allByTestId('spec-doc-show')[0])).toBe('Xem trong trình soạn');
    expect(textOf(allByTestId('spec-doc-op')[0].querySelector('.summary'))).toBe('List pets');
    expect(textOf(byTestId('spec-doc-title'))).toContain('Pets API');
  });
});
