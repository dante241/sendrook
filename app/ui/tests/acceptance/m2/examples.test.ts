// Saving responses as examples, listing/renaming them on the request, and
// opening one read-only in the viewer.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { responses } from '../../../src/lib/stores/responses';
import {
  ID,
  arg,
  bootWorkspace,
  calls,
  byTestId,
  callCount,
  errorInfo,
  exampleSummary,
  lastCall,
  one,
  openRequest,
  requestTab,
  responseView,
  showResponse,
  typeInto,
  type Json,
  type World,
} from '../harness';
import { find, settle, trCode } from './helpers';

const SNAPSHOT = '01HXACCEPTS0000000000000S7';
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

async function openDialog(patch: Partial<World> = {}) {
  const booted = await bootWorkspace(patch);
  await showResponse(ID.list, responseView({ snapshot_id: SNAPSHOT }));
  await fireEvent.click(await find('resp-save-example'));
  const dialog = await find('example-save-dialog');
  return { ...booted, dialog };
}

describe('saving an example', () => {
  it('a completed response offers to save; the dialog proposes "<status> <reason>" and warns about workspace data', async () => {
    const { dialog } = await openDialog();
    expect((one('example-name', dialog) as HTMLInputElement).value).toBe('200 OK');
    const prose = Array.from(dialog.querySelectorAll('p')).map((p) => p.textContent?.trim() ?? '');
    expect(prose.some((t) => t.length > 0)).toBe(true);
  });

  it('saves under the typed name and lists the headers that were stripped', async () => {
    const { dialog } = await openDialog({
      handlers: {
        example_save: (a: Json) => ({
          summary: exampleSummary('01HXACCEPTE0000000000000E1', ID.list, a.name),
          stripped_headers: ['Set-Cookie', 'Authorization'],
        }),
      },
    });
    await typeInto(one('example-name', dialog)!, 'Success');
    await fireEvent.click(one('example-save-confirm', dialog)!);
    await waitFor(() => expect(callCount('example_save')).toBe(1));
    const call = lastCall('example_save');
    expect(arg(call, 'request_id')).toBe(ID.list);
    expect(call.source).toEqual({ type: 'snapshot', id: SNAPSHOT });
    expect(call.name).toBe('Success');
    expect(arg(call, 'keep_sensitive')).toBe(false);
    const stripped = await find('example-stripped');
    expect(stripped.textContent).toContain('Set-Cookie');
    expect(stripped.textContent).toContain('Authorization');
  });

  it('keeping sensitive headers is passed to the save', async () => {
    const { dialog } = await openDialog();
    await fireEvent.click(one('example-keep-sensitive', dialog)!);
    await fireEvent.click(one('example-save-confirm', dialog)!);
    await waitFor(() => expect(callCount('example_save')).toBe(1));
    expect(arg(lastCall('example_save'), 'keep_sensitive')).toBe(true);
  });

  it('an invalid name shows the translated error and keeps the dialog open', async () => {
    const { dialog } = await openDialog({
      handlers: {
        example_save: () => {
          throw errorInfo('example.invalid_name');
        },
      },
    });
    await typeInto(one('example-name', dialog)!, '   ');
    await fireEvent.click(one('example-save-confirm', dialog)!);
    const error = await find('example-error');
    expect(error.textContent).toContain(trCode('en', 'example.invalid_name'));
    await settle();
    expect(one('example-save-dialog')).not.toBeNull();
  });
});

describe('examples of a request', () => {
  const ok = exampleSummary('01HXACCEPTE0000000000000E1', ID.list, 'Success', 200);
  const missing = exampleSummary('01HXACCEPTE0000000000000E2', ID.list, 'Not found', 404);

  it('lists name and status per example and renames inline', async () => {
    await bootWorkspace({ examples: { [ID.list]: [ok, missing] } });
    await openRequest(ID.list, true);
    await requestTab('examples');
    const list = await find('example-list');
    await waitFor(() => expect(byTestId('example-row', list)).toHaveLength(2));
    const row = byTestId('example-row', list).find((r) => r.dataset.id === missing.id)!;
    expect(row.textContent).toContain('Not found');
    expect(row.textContent).toContain('404');

    await fireEvent.click(one('example-rename', row)!);
    const input = await waitFor(() => {
      const el = row.querySelector<HTMLInputElement>('input');
      if (!el) throw new Error('no inline rename input');
      return el;
    });
    await typeInto(input, 'Missing user');
    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(lastCall('example_rename')).toEqual({ id: missing.id, name: 'Missing user' }));
  });

  it('opening an example shows its body read-only with a badge and no sent request or timing', async () => {
    await bootWorkspace({ examples: { [ID.list]: [ok] }, responseBody: '{"saved": true}' });
    await openRequest(ID.list, true);
    await requestTab('examples');
    const list = await find('example-list');
    const row = await waitFor(() => {
      const r = byTestId('example-row', list).find((el) => el.dataset.id === ok.id);
      if (!r) throw new Error('example row not rendered');
      return r;
    });
    await fireEvent.click(row);
    await waitFor(() => expect(callCount('example_open')).toBe(1));
    const viewId = arg(lastCall('example_open'), 'view_id');
    expect(viewId).toMatch(UUID);
    expect(lastCall('example_open').id).toBe(ok.id);
    await find('example-view-badge');
    await waitFor(() => expect(one('response-body')?.textContent).toContain('saved'));
    expect(arg(lastCall('response_text'), 'tab_id')).toBe(viewId);
    expect(one('sent-panel')).toBeNull();
    expect(one('resp-time')).toBeNull();
  });

  it('the responses store opens examples under fresh view ids', async () => {
    await bootWorkspace({ examples: { [ID.list]: [ok] } });
    const first = await responses.openExample(ok.id);
    const second = await responses.openExample(ok.id);
    expect(first).toMatch(UUID);
    expect(second).toMatch(UUID);
    expect(first).not.toBe(second);
    expect(new Set((calls('example_open') as Json[]).map((c) => arg(c, 'view_id')))).toEqual(new Set([first, second]));
  });
});
