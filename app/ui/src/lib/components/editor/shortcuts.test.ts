// Send and save shortcuts act on what the editor shows, including text not committed yet.

import { EditorView } from '@codemirror/view';
import { fireEvent, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import {
  ID,
  bootWorkspace,
  calls,
  callCount,
  defaultRequests,
  openRequest,
  press,
  request,
  reveal,
  type Json,
} from '../../../../tests/acceptance/harness';

function edits(kind: string): Json[] {
  return (calls('request_edit' as never) as Json[]).map((a) => a.edit).filter((e) => e && kind in e).map((e) => e[kind]);
}

describe('send and save shortcuts', () => {
  it('send commits URL bar text still being typed before sending', async () => {
    let urlsAtSend: Json[] = [];
    await bootWorkspace({ handlers: { request_send: () => void (urlsAtSend = edits('Url')) } });
    await openRequest(ID.list, true);
    const url = (await screen.findByTestId('url-input')) as HTMLInputElement;
    url.focus();
    await fireEvent.input(url, { target: { value: 'https://api.x/typed' } });

    press('Enter', { mod: true });

    await waitFor(() => expect(callCount('request_send')).toBe(1));
    expect(urlsAtSend).toEqual(['https://api.x/typed']);
  });

  it('save commits body text still inside the typing pause before saving', async () => {
    const body = { type: 'raw', lang: 'json', text: '{}' };
    let bodiesAtSave: Json[] = [];
    const draft = { request: request(ID.list, 'List users', 'POST', 'https://api.x/users', { body }), dirty: false, conflict: null };
    await bootWorkspace({
      requests: { ...defaultRequests(), [ID.list]: draft.request },
      handlers: { request_save: () => ((bodiesAtSave = edits('Body')), draft) },
    });
    await openRequest(ID.list, true);
    await reveal('body-mode');
    const el = await waitFor(() => document.querySelector<HTMLElement>('.cm-editor') ?? Promise.reject(new Error('no editor')));
    const view = EditorView.findFromDOM(el)!;
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: '{"a":1}' } });

    press('s', { mod: true });

    await waitFor(() => expect(callCount('request_save')).toBe(1));
    expect(bodiesAtSave).toEqual([{ type: 'raw', lang: 'json', text: '{"a":1}' }]);
  });
});
