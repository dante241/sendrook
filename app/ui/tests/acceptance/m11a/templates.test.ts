// A template selected in the Extensions window. The toolbar shows its name, kind, path and workspace.
// The preview is read-only: method, URL and headers for a request, and description, Headers and Body
// for a snippet. Rename… goes through `PromptDialog`, and Delete asks first. `templates://changed`
// reloads the list and keeps a valid selection. List warnings show translated under Templates.
//
// | Clause  | Tests |
// | AC-25.a | ac25_a_* (type styles: fidelity AC-29) |
// | AC-25.b | ac25_b_* |
// | AC-25.c | ac25_c_* |
// | AC-25.d | ac25_d_* |
// | AC-25.e | ac25_e_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  BROKEN,
  DEFAULT_ID,
  JSON_BODY,
  JSON_BODY_INFO,
  PAGINATED,
  PAGINATED_INFO,
  PAGINATED_URL,
  TENANT,
  TENANT_INFO,
  alertOf,
  answerPrompt,
  backend,
  callsOf,
  cancelAlert,
  closeWindow,
  codeText,
  confirmAlert,
  diagnostic,
  extRow,
  extRows,
  find,
  one,
  openExtensions,
  promptInput,
  resetBackend,
  selected,
  selectedItems,
  settle,
  templateList,
  templatesChanged,
  text,
  textNodes,
} from './helpers';

beforeEach(() => resetBackend());
afterEach(closeWindow);

const item = (path: string) => `template:${path}`;

async function preview(): Promise<HTMLElement> {
  return find('ext-template-preview');
}

describe('AC-25 template detail', () => {
  it('ac25_a_request_template_subtitle_and_read_only_preview', async () => {
    await openExtensions({ item: item(PAGINATED) });
    await selected(item(PAGINATED));
    await waitFor(() => expect(text(one('ext-toolbar-title'))).toBe('Paginated GET'));
    expect(text(one('ext-toolbar-subtitle'))).toBe(`Request template · ${PAGINATED} · Shop`);
    const p = await preview();
    await waitFor(() => expect(text(p)).toContain(PAGINATED_URL));
    expect(textNodes(p)).toContain('GET');
    expect(text(p)).toContain('Accept');
    expect(text(p)).toContain('application/json');
    expect(p.querySelectorAll('input:not([readonly]):not([disabled]), textarea:not([readonly]):not([disabled]), [contenteditable="true"]')).toHaveLength(0);
  });

  it('ac25_b_snippet_subtitle_description_and_headers_without_body', async () => {
    await openExtensions({ item: item(TENANT) });
    await waitFor(() => expect(text(one('ext-toolbar-title'))).toBe('Tenant headers'));
    expect(text(one('ext-toolbar-subtitle'))).toBe(`Snippet · ${TENANT} · Shop`);
    const p = await preview();
    await waitFor(() => expect(text(p)).toContain('Headers every tenant call needs'));
    for (const s of ['X-Tenant', '{{tenant}}', 'x-request-source', 'sendrook']) expect(text(p), s).toContain(s);
    expect(textNodes(p)).toContain('Headers');
    expect(textNodes(p)).not.toContain('Body');
  });

  it('ac25_b_a_snippet_with_a_body_shows_the_body_card', async () => {
    backend.templates = templateList([PAGINATED_INFO, JSON_BODY_INFO, TENANT_INFO]);
    await openExtensions({ item: item(JSON_BODY) });
    await waitFor(() => expect(text(one('ext-toolbar-subtitle'))).toBe(`Snippet · ${JSON_BODY} · Shop`));
    const p = await preview();
    await waitFor(() => expect(textNodes(p)).toContain('Body'));
    expect(p.textContent).toContain('"page": 1');
  });

  it('ac25_c_rename_prompts_with_the_current_name_then_renames', async () => {
    await openExtensions({ item: item(PAGINATED) });
    await fireEvent.click(await find('ext-template-rename'));
    expect((await promptInput()).value).toBe('Paginated GET');
    await answerPrompt('Paged');
    await waitFor(() => expect(callsOf('template_rename')).toEqual([{ path: PAGINATED, name: 'Paged' }]));
  });

  it('ac25_c_delete_asks_then_deletes', async () => {
    await openExtensions({ item: item(TENANT) });
    await fireEvent.click(await find('ext-template-delete'));
    await confirmAlert(await alertOf('ext-template-delete-alert'));
    await waitFor(() => expect(callsOf('template_delete')).toEqual([{ path: TENANT }]));
  });

  it('ac25_c_cancelled_delete_calls_nothing', async () => {
    await openExtensions({ item: item(TENANT) });
    await fireEvent.click(await find('ext-template-delete'));
    await cancelAlert(await alertOf('ext-template-delete-alert'));
    await waitFor(() => expect(one('ext-template-delete-alert')).toBeNull());
    await settle(50);
    expect(callsOf('template_delete')).toEqual([]);
  });

  it('ac25_d_templates_changed_reloads_the_list', async () => {
    await openExtensions();
    await extRow(item(TENANT));
    const before = callsOf('template_list').length;
    backend.templates = templateList([JSON_BODY_INFO, PAGINATED_INFO, TENANT_INFO]);
    await templatesChanged([JSON_BODY], 'extensions');
    await waitFor(() => expect(callsOf('template_list').length).toBeGreaterThan(before));
    await extRow(item(JSON_BODY));
  });

  it('ac25_d_a_removed_selection_falls_back_to_the_first_item', async () => {
    await openExtensions({ item: item(TENANT) });
    await selected(item(TENANT));
    backend.templates = templateList([PAGINATED_INFO]);
    await templatesChanged([TENANT], 'extensions');
    await waitFor(() => expect(extRows().map((r) => r.dataset.item)).not.toContain(item(TENANT)));
    // D37: "the first item" is the first template left, never a theme while a template remains.
    await waitFor(() => expect(selectedItems()).toEqual([item(PAGINATED)]));
  });

  it('ac25_d_b_no_template_left_falls_back_to_the_theme_in_use', async () => {
    await openExtensions({ item: item(TENANT) });
    await selected(item(TENANT));
    backend.templates = templateList([]);
    await templatesChanged([TENANT], 'extensions');
    await waitFor(() => expect(extRows().map((r) => r.dataset.item)).not.toContain(item(TENANT)));
    await waitFor(() => expect(selectedItems()).toEqual([`theme:${DEFAULT_ID}`]));
  });

  it('ac25_e_parse_warning_shows_translated_with_its_path_under_templates', async () => {
    backend.templates = templateList(undefined, [diagnostic('request_template.parse', { path: BROKEN })]);
    await openExtensions();
    const warnings = await find('ext-template-warnings');
    const want = codeText('en', 'request_template.parse', { path: BROKEN });
    expect(text(warnings)).toContain(want);
    expect(want).toContain(BROKEN);
    expect(one('ext-section-templates')!.contains(warnings)).toBe(true);
  });
});
