import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { language } from '@codemirror/language';
import { forEachDiagnostic } from '@codemirror/lint';
import { EditorView } from '@codemirror/view';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Body_Serialize, RawLang } from '../../bindings';
import type { CommandName } from '../../ipc';
import { toasts } from '../../stores/toasts';
import { calls, mockCommands } from '../../../test/ipc-mock';
import BodyEditor from './BodyEditor.svelte';

const dialog = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: dialog.open }));

const REQ = '01HXBODYR00000000000000R1';

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

/** A request whose body is `body`; `request_edit({Body})` replaces it, other commands come from `extra`. */
function world(body: Body_Serialize, extra: Handlers = {}) {
  let request: any = {
    id: REQ,
    name: 'Upload',
    method: 'POST',
    url: 'https://api.x/upload',
    params: [],
    path_params: [],
    headers: [],
    disabled_auto_headers: [],
    body,
    auth: { type: 'inherit' },
    settings: {},
  };
  mockCommands({
    request_get: () => ({ request, dirty: false, conflict: null }),
    request_edit: ({ edit }) => {
      if (edit.Body) request = { ...request, body: edit.Body };
      return { request, dirty: true, conflict: null };
    },
    ...extra,
  });
}

function raw(lang: RawLang, text: string): Body_Serialize {
  return { type: 'raw', lang, text } as Body_Serialize;
}

async function editorView(container: HTMLElement): Promise<EditorView> {
  const el = await waitFor(() => {
    const found = container.querySelector<HTMLElement>('.cm-editor');
    expect(found).not.toBeNull();
    return found!;
  });
  const view = EditorView.findFromDOM(el);
  expect(view).not.toBeNull();
  return view!;
}

function editedBodies(): any[] {
  return calls('request_edit')
    .map((c: any) => c.edit?.Body)
    .filter(Boolean);
}

beforeEach(() => {
  dialog.open.mockReset();
  toasts.clear();
});

afterEach(() => {
  cleanup();
});

describe('raw body editor', () => {
  it('reports a JSON syntax diagnostic on line 1 while typing', async () => {
    world(raw('json', '{"a":1,'));
    const { container } = render(BodyEditor, { id: REQ });
    const view = await editorView(container);
    await waitFor(
      () => {
        expect(container.querySelector('.cm-lint-marker-error')).not.toBeNull();
        const lines: number[] = [];
        forEachDiagnostic(view.state, (d) => lines.push(view.state.doc.lineAt(d.from).number));
        expect(lines).toContain(1);
      },
      { timeout: 3000 },
    );
  });

  it('Format replaces the text with the engine result, keeping big numbers verbatim', async () => {
    const input = '{"n":12345678901234567890,"a":[1,2]}';
    const pretty = '{\n  "n": 12345678901234567890,\n  "a": [\n    1,\n    2\n  ]\n}';
    world(raw('json', input), { request_format_body: () => pretty });
    const { container, getByTestId } = render(BodyEditor, { id: REQ });
    const view = await editorView(container);
    await waitFor(() => expect(view.state.doc.toString()).toBe(input));

    await fireEvent.click(getByTestId('body-format'));

    await waitFor(() => expect(view.state.doc.toString()).toBe(pretty));
    expect(calls('request_format_body')).toContainEqual(expect.objectContaining({ lang: 'json', text: input }));
    expect(view.state.doc.toString()).toContain('12345678901234567890');
    expect(view.state.doc.line(2).text.startsWith('  "n"')).toBe(true);
    await waitFor(() => expect(editedBodies()).toContainEqual(expect.objectContaining({ type: 'raw', text: pretty })));
  });

  it('Format error shows a toast with line/column and leaves the text unchanged', async () => {
    const input = '{"a":1,';
    world(raw('json', input), {
      request_format_body: () => {
        throw { code: 'format.json_invalid', message: 'invalid JSON', detail: { line: '1', column: '8' } };
      },
    });
    const { container, getByTestId } = render(BodyEditor, { id: REQ });
    const view = await editorView(container);
    await waitFor(() => expect(view.state.doc.toString()).toBe(input));

    await fireEvent.click(getByTestId('body-format'));

    await waitFor(() =>
      expect(get(toasts)).toContainEqual(
        expect.objectContaining({
          kind: 'error',
          error: expect.objectContaining({ code: 'format.json_invalid', detail: { line: '1', column: '8' } }),
        }),
      ),
    );
    expect(view.state.doc.toString()).toBe(input);
    expect(editedBodies()).toEqual([]);
  });

  it.each([
    ['xml', '<a><b>1</b></a>'],
    ['html', '<p class="x">hi</p>'],
    ['javascript', 'const a = "s"; // c'],
  ] as const)('highlights %s with the matching CodeMirror language and has a fold gutter', async (lang, text) => {
    world(raw(lang, text));
    const { container } = render(BodyEditor, { id: REQ });
    const view = await editorView(container);
    await waitFor(() => expect(view.state.doc.toString()).toBe(text));
    expect(view.state.facet(language)?.name).toBe(lang);
    await waitFor(() => expect(container.querySelector('.cm-content span[class]')).not.toBeNull());
    expect(container.querySelector('.cm-foldGutter')).not.toBeNull();
  });

  it('text mode is plain text with a fold gutter', async () => {
    world(raw('text', 'plain words'));
    const { container } = render(BodyEditor, { id: REQ });
    const view = await editorView(container);
    await waitFor(() => expect(view.state.doc.toString()).toBe('plain words'));
    expect(view.state.facet(language)).toBeNull();
    expect(container.querySelector('.cm-foldGutter')).not.toBeNull();
  });

  it('JSON mode uses the JSON language and has a fold gutter', async () => {
    world(raw('json', '{"a":[1,2]}'));
    const { container } = render(BodyEditor, { id: REQ });
    const view = await editorView(container);
    await waitFor(() => expect(view.state.doc.toString()).toBe('{"a":[1,2]}'));
    expect(view.state.facet(language)?.name).toBe('json');
    expect(container.querySelector('.cm-foldGutter')).not.toBeNull();
  });
});

describe('file picking', () => {
  const multipart = {
    type: 'multipart',
    parts: [
      { name: 'note', enabled: true, value: { type: 'text', value: 'hi' } },
      { name: 'file', enabled: true, value: { type: 'file', path: '' } },
    ],
  } as Body_Serialize;

  it('multipart file goes through workspace_relative_path and stores its result', async () => {
    dialog.open.mockResolvedValue('/w/data/a.png');
    world(multipart, { workspace_relative_path: () => 'data/a.png' });
    const { container } = render(BodyEditor, { id: REQ });
    const pick = await waitFor(() => {
      const el = container.querySelector<HTMLElement>('[data-testid="multipart-pick"][data-index="1"]');
      expect(el).not.toBeNull();
      return el!;
    });

    await fireEvent.click(pick);

    await waitFor(() => expect(calls('workspace_relative_path')).toContainEqual({ path: '/w/data/a.png' }));
    await waitFor(() => expect(editedBodies().length).toBeGreaterThan(0));
    const body = editedBodies().at(-1);
    expect(body.type).toBe('multipart');
    expect(body.parts[1]).toMatchObject({ name: 'file', value: { type: 'file', path: 'data/a.png' } });
    expect(body.parts[0]).toMatchObject({ name: 'note', value: { type: 'text', value: 'hi' } });
  });

  it('a path the engine returns verbatim (outside allowed) is stored as returned', async () => {
    dialog.open.mockResolvedValue('/outside/s.png');
    world(multipart, { workspace_relative_path: ({ path }) => path });
    const { container } = render(BodyEditor, { id: REQ });
    const pick = await waitFor(() => {
      const el = container.querySelector<HTMLElement>('[data-testid="multipart-pick"][data-index="1"]');
      expect(el).not.toBeNull();
      return el!;
    });

    await fireEvent.click(pick);

    await waitFor(() => expect(calls('workspace_relative_path')).toContainEqual({ path: '/outside/s.png' }));
    await waitFor(() => expect(editedBodies().length).toBeGreaterThan(0));
    expect(editedBodies().at(-1).parts[1]).toMatchObject({ value: { type: 'file', path: '/outside/s.png' } });
  });

  it('a file outside the workspace shows a toast and leaves the body unchanged', async () => {
    dialog.open.mockResolvedValue('/outside/s.bin');
    world({ type: 'binary', path: 'data/a.bin' } as Body_Serialize, {
      workspace_relative_path: () => {
        throw { code: 'workspace.path_outside', message: 'outside', detail: { path: '/outside/s.bin' } };
      },
    });
    const { findByTestId } = render(BodyEditor, { id: REQ });

    await fireEvent.click(await findByTestId('binary-pick'));

    await waitFor(() =>
      expect(get(toasts)).toContainEqual(
        expect.objectContaining({
          kind: 'error',
          error: expect.objectContaining({ code: 'workspace.path_outside', detail: { path: '/outside/s.bin' } }),
        }),
      ),
    );
    expect(calls('workspace_relative_path')).toContainEqual({ path: '/outside/s.bin' });
    expect(editedBodies()).toEqual([]);
    expect((await findByTestId('binary-file-info')).textContent).toContain('a.bin');
  });

  it('binary body shows the picked file name and stores the engine path', async () => {
    dialog.open.mockResolvedValue('/w/data/b.bin');
    world({ type: 'binary', path: 'data/a.bin' } as Body_Serialize, { workspace_relative_path: () => 'data/b.bin' });
    const { findByTestId } = render(BodyEditor, { id: REQ });
    expect((await findByTestId('binary-file-info')).textContent).toContain('a.bin');

    await fireEvent.click(await findByTestId('binary-pick'));

    await waitFor(() => expect(calls('workspace_relative_path')).toContainEqual({ path: '/w/data/b.bin' }));
    await waitFor(() =>
      expect(editedBodies()).toContainEqual(expect.objectContaining({ type: 'binary', path: 'data/b.bin' })),
    );
    await waitFor(async () => expect((await findByTestId('binary-file-info')).textContent).toContain('b.bin'));
  });
});
