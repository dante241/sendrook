// Body editor: lint, Format, highlighting + folding per language, file picks
// through `workspace_relative_path`, binary file info (AC-07.*), and the request
// Settings tab (AC-08.b).

import { fireEvent, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  bootWorkspace,
  byTestId,
  calls,
  defaultRequests,
  defaultWorld,
  errorInfo,
  lastCall,
  openRequest,
  request,
  reveal,
  toast,
  tr,
  userSettings,
  type Json,
} from './harness';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

beforeEach(() => {
  dialog.open.mockReset();
  dialog.save.mockReset();
});

function withBody(body: Json) {
  return { ...defaultRequests(), [ID.list]: request(ID.list, 'List users', 'POST', 'https://api.x/users', { body }) };
}

function bodyEdits(): Json[] {
  return (calls('request_edit' as never) as Json[]).map((a) => a.edit?.Body).filter(Boolean);
}

async function editorFor(body: Json, patch: Json = {}) {
  await bootWorkspace({ requests: withBody(body), ...patch });
  await openRequest(ID.list, true);
  await reveal('body-mode');
}

function editorText(): string {
  return Array.from(document.querySelectorAll('.cm-editor .cm-line'))
    .map((l) => l.textContent)
    .join('\n');
}

describe('body editor', () => {
  it('ac07_a_json_lint_marks_line_one', async () => {
    await editorFor({ type: 'raw', lang: 'json', text: '{"a":1,' });
    await waitFor(() => expect(document.querySelector('.cm-lint-marker-error')).not.toBeNull(), { timeout: 4000 });
    const gutterLines = Array.from(document.querySelectorAll('.cm-gutterElement')).filter((g) =>
      g.querySelector('.cm-lint-marker-error'),
    );
    expect(gutterLines.length).toBeGreaterThan(0);
  });

  it('ac07_b_format_replaces_text_with_engine_result', async () => {
    const text = '{"n":12345678901234567890,"a":[1,2]}';
    const pretty = '{\n  "n": 12345678901234567890,\n  "a": [\n    1,\n    2\n  ]\n}';
    await editorFor(
      { type: 'raw', lang: 'json', text },
      { handlers: { request_format_body: () => pretty } },
    );
    await fireEvent.click(await screen.findByTestId('body-format'));
    await waitFor(() => expect(lastCall('request_format_body')).toMatchObject({ text }));
    expect(String(lastCall('request_format_body').lang).toLowerCase()).toBe('json');
    await waitFor(() => expect(bodyEdits().at(-1)).toMatchObject({ type: 'raw', text: pretty }));
    await waitFor(() => expect(editorText()).toContain('12345678901234567890'));
  });

  for (const [lang, text] of [
    ['json', '{"a": {"b": 1}}'],
    ['xml', '<a>\n  <b>1</b>\n</a>'],
    ['html', '<div>\n  <p>x</p>\n</div>'],
    ['javascript', 'function f() {\n  return 1;\n}'],
  ] as const) {
    it(`ac07_d_${lang}_highlighted_with_fold_gutter`, async () => {
      await editorFor({ type: 'raw', lang, text });
      await waitFor(() => expect(document.querySelector('.cm-editor')).not.toBeNull());
      await waitFor(() => expect(document.querySelectorAll('.cm-editor .cm-line span').length).toBeGreaterThan(0));
      expect(document.querySelector('.cm-foldGutter')).not.toBeNull();
    });
  }

  it('ac07_d_text_mode_has_editor', async () => {
    await editorFor({ type: 'raw', lang: 'text', text: 'plain words' });
    await waitFor(() => expect(editorText()).toContain('plain words'));
  });

  it('ac07_e_multipart_file_saved_as_relative_path_from_engine', async () => {
    dialog.open.mockResolvedValue('/w/data/a.png');
    await editorFor(
      { type: 'multipart', parts: [{ name: 'f', enabled: true, value: { type: 'file', path: '', content_type: null } }] },
      { handlers: { workspace_relative_path: () => 'data/a.png' } },
    );
    const pick = await waitFor(() => {
      const p = byTestId('multipart-pick').find((el) => el.dataset.index === '0');
      if (!p) throw new Error('no multipart-pick');
      return p;
    });
    await fireEvent.click(pick);
    await waitFor(() => expect(lastCall('workspace_relative_path')).toEqual({ path: '/w/data/a.png' }));
    await waitFor(() =>
      expect(bodyEdits().at(-1)).toMatchObject({
        type: 'multipart',
        parts: [expect.objectContaining({ name: 'f', value: expect.objectContaining({ type: 'file', path: 'data/a.png' }) })],
      }),
    );
  });

  it('ac07_f_binary_shows_file_name_and_size', async () => {
    dialog.open.mockResolvedValue('/w/data/a.bin');
    await editorFor({ type: 'binary', path: 'data/a.bin' });
    const info = await reveal('binary-file-info');
    // 1229 bytes, Intl-formatted in powers of 1024, never raw bytes.
    await waitFor(() => expect(info.textContent?.trim()).toBe('a.bin · 1.2 KB'));
    expect(lastCall('workspace_file_size')).toEqual({ path: 'data/a.bin' });
    await fireEvent.click(await screen.findByTestId('binary-pick'));
    await waitFor(() => expect(lastCall('workspace_relative_path')).toEqual({ path: '/w/data/a.bin' }));
    await waitFor(() => expect(bodyEdits().at(-1)).toMatchObject({ type: 'binary', path: 'data/a.bin' }));
    await waitFor(() => expect(screen.getByTestId('binary-file-info').textContent?.trim()).toBe('a.bin · 1.2 KB'));
  });

  it('ac07_g_format_error_toast_keeps_text', async () => {
    const text = '{"a":1,';
    await editorFor(
      { type: 'raw', lang: 'json', text },
      {
        handlers: {
          request_format_body: () => {
            throw errorInfo('format.json_invalid', { line: '1', column: '8' });
          },
        },
      },
    );
    await fireEvent.click(await screen.findByTestId('body-format'));
    const t = await toast('format.json_invalid');
    expect(t.textContent).toMatch(/1/);
    expect(t.textContent).toMatch(/8/);
    expect(bodyEdits().length).toBe(0);
    expect(editorText()).toBe(text);
  });

  it('ac07_h_outside_path_toast_then_allowed_absolute', async () => {
    dialog.open.mockResolvedValue('/outside/a.png');
    const part = { type: 'multipart', parts: [{ name: 'f', enabled: true, value: { type: 'file', path: '', content_type: null } }] };
    await editorFor(part, {
      handlers: {
        workspace_relative_path: () => {
          throw errorInfo('workspace.path_outside', { path: '/outside/a.png' });
        },
      },
    });
    const pick = await waitFor(() => byTestId('multipart-pick')[0] ?? Promise.reject(new Error('no pick')));
    await fireEvent.click(pick);
    await toast('workspace.path_outside');
    expect(bodyEdits().length).toBe(0);

    await editorFor(part, {
      settings: userSettings({ allow_outside_workspace: true }),
      handlers: { workspace_relative_path: (a: Json) => a.path },
    });
    await fireEvent.click(await waitFor(() => byTestId('multipart-pick')[0] ?? Promise.reject(new Error('no pick'))));
    await waitFor(() =>
      expect(bodyEdits().at(-1)).toMatchObject({
        parts: [expect.objectContaining({ value: expect.objectContaining({ path: '/outside/a.png' }) })],
      }),
    );
  });
});

describe('request settings tab', () => {
  it('ac08_b_rows_show_value_and_source', async () => {
    const explain = defaultWorld().explain;
    explain.levels = [
      [{ Folder: ID.auth }, 'Auth', { verify_tls: false }],
      ['Workspace', 'W', { timeout_ms: 5000 }],
    ];
    await bootWorkspace({ explain });
    await openRequest(ID.list, true);
    await reveal('setting-row');
    const rowOf = (field: string) => byTestId('setting-row').find((r) => r.dataset.field === field);
    await waitFor(() => expect(rowOf('timeout_ms')).toBeTruthy());
    const source = (field: string) => String(rowOf(field)!.dataset.source).toLowerCase();
    const shown = (field: string) => rowOf(field)!.textContent ?? '';
    expect(source('timeout_ms')).toBe('workspace');
    expect(shown('timeout_ms')).toContain('5');
    expect(shown('timeout_ms')).toContain(tr('en', 'body-settings-source-workspace'));
    expect(source('verify_tls')).toBe('folder');
    expect(shown('verify_tls')).toContain(tr('en', 'body-settings-source-folder', { name: 'Auth' }));
    expect(source('follow_redirects')).toBe('default');
    expect(shown('follow_redirects')).toContain(tr('en', 'body-settings-source-default'));
    expect(source('max_redirects')).toBe('default');
    expect(shown('max_redirects')).toContain('10');
    expect(lastCall('settings_explain')).toMatchObject({ target: { Item: ID.list } });
  });

  it('ac08_c_override_calls_settings_set_level', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    await reveal('setting-row');
    const override = await waitFor(() => {
      const b = byTestId('setting-override').find((el) => el.dataset.field === 'timeout_ms');
      if (!b) throw new Error('no override');
      return b;
    });
    await fireEvent.click(override);
    await waitFor(() => expect(lastCall('settings_set_level')).toMatchObject({ target: { Item: ID.list } }));
  });
});
