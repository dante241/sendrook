// Body snippets from the raw body editor: the palette commands belong to the editor while it (or a
// dialog over it) has focus, Save takes the selection or the whole text, Insert replaces the selection
// with the chosen snippet's text in one undoable step.
import { undo } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import { availability, executeCommand } from '../../commands';
import { askTemplateName, snippetPick, templateAsk } from '../../stores/templates';
import BodyEditor from './BodyEditor.svelte';

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

const REQ = '01HXBODYSNIP000000000000R1';
const TEXT = '{"a":1,"b":2}';

function world(snippetBody: string | null = '"c":3') {
  let request: any = { id: REQ, name: 'Create', method: 'POST', url: 'https://x', params: [], path_params: [], headers: [], body: { type: 'raw', lang: 'json', text: TEXT } };
  mockCommands({
    request_get: () => ({ request, dirty: false, conflict: null }),
    request_edit: ({ edit }) => {
      request = { ...request, body: edit.Body };
      return { request, dirty: true, conflict: null };
    },
    template_read: () => ({ kind: 'snippet', snippet: { name: 'C', headers: [], body: snippetBody } }),
  });
}

async function focusedView(container: HTMLElement): Promise<EditorView> {
  const el = await waitFor(() => {
    const found = container.querySelector<HTMLElement>('.cm-editor');
    expect(found).not.toBeNull();
    return found!;
  });
  const view = EditorView.findFromDOM(el)!;
  await waitFor(() => expect(view.state.doc.toString()).toBe(TEXT));
  view.contentDOM.focus();
  await fireEvent.focusIn(view.contentDOM);
  return view;
}

beforeEach(() => askTemplateName(null));
afterEach(() => {
  get(snippetPick)?.(null);
  askTemplateName(null);
  cleanup();
});

describe('body snippet commands', () => {
  it('belong to the editor while focus is in it or in a dialog over it, and leave with focus', async () => {
    world();
    const { container } = render(BodyEditor, { id: REQ });
    expect(availability('snippet-insert').enabled).toBe(false);
    await focusedView(container);
    expect(availability('snippet-insert').enabled).toBe(true);

    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    const field = document.createElement('input');
    dialog.append(field);
    const outside = document.createElement('button');
    document.body.append(dialog, outside);
    field.focus();
    expect(availability('snippet-save-body').enabled).toBe(true);
    outside.focus();
    expect(availability('snippet-save-body').enabled).toBe(false);
    dialog.remove();
    outside.remove();
  });

  it('are given back when the editor goes away', async () => {
    world();
    const { container, unmount } = render(BodyEditor, { id: REQ });
    await focusedView(container);
    unmount();
    expect(availability('snippet-insert').enabled).toBe(false);
  });

  it('Save takes the selection, else the whole text', async () => {
    world();
    const { container } = render(BodyEditor, { id: REQ });
    const view = await focusedView(container);
    view.dispatch({ selection: { anchor: 1, head: 6 } });
    await executeCommand('snippet-save-body');
    expect(get(templateAsk)).toEqual({ kind: 'snippet', headers: [], body: '"a":1' });
    view.dispatch({ selection: { anchor: 2 } });
    await executeCommand('snippet-save-body');
    expect(get(templateAsk)).toEqual({ kind: 'snippet', headers: [], body: TEXT });
  });

  it('Insert replaces the selection with the snippet text in one undo step', async () => {
    world();
    const { container } = render(BodyEditor, { id: REQ });
    const view = await focusedView(container);
    view.dispatch({ selection: { anchor: 7, head: 12 } });
    const running = executeCommand('snippet-insert');
    await waitFor(() => expect(get(snippetPick)).not.toBeNull());
    get(snippetPick)!('templates/c.snippet.yaml');
    await running;
    expect(calls('template_read')).toEqual([{ path: 'templates/c.snippet.yaml' }]);
    expect(view.state.doc.toString()).toBe('{"a":1,"c":3}');
    await waitFor(() => expect(calls('request_edit')).toHaveLength(1), { timeout: 2000 });
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).toBe(TEXT);
  });

  it('dismissing the choice or a snippet without a body changes nothing', async () => {
    world(null);
    const { container } = render(BodyEditor, { id: REQ });
    const view = await focusedView(container);
    const dismissed = executeCommand('snippet-insert');
    await waitFor(() => expect(get(snippetPick)).not.toBeNull());
    get(snippetPick)!(null);
    await dismissed;
    expect(calls('template_read')).toEqual([]);

    const empty = executeCommand('snippet-insert');
    await waitFor(() => expect(get(snippetPick)).not.toBeNull());
    get(snippetPick)!('templates/c.snippet.yaml');
    await empty;
    expect(view.state.doc.toString()).toBe(TEXT);
  });
});
