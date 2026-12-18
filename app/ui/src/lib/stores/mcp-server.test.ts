// The MCP server store over the IPC double: activity read at start and activity events merge by `seq`
// (no duplicate, newest 100 kept), a status event that beats the first read wins, a question waits while
// another modal is open, questions show one at a time, and one the server closed before it showed is
// dropped unanswered.

import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import { holdModal } from '../ui/modal';
import { answerMcpAsk, mcpActivity, mcpAsk, mcpStatus, resetMcpServerStore, startMcpServerStore } from './mcp-server';
import { notify } from './notify';

type Json = Record<string, any>;

const status = (patch: Json = {}): Json => ({ state: 'running', port: 7731, addr: '127.0.0.1:7731', client: null, error: null, ...patch });
const row = (seq: number): Json => ({
  seq,
  at_ms: seq,
  client: 'Cursor',
  tool: 'list_collections',
  workspace: null,
  request: null,
  outcome: 'ok',
  code: null,
  status: null,
  elapsed_ms: 1,
  in_app: false,
});
const ask = (id: string): Json => ({
  id,
  client: 'Cursor',
  workspace: '/w',
  request_name: 'Echo',
  method: 'GET',
  kind: 'http',
  environment: null,
  snippet: 'curl x',
  unsaved: false,
  in_app: false,
});

/** Lets pending promises and listener registrations finish. */
const flush = () => new Promise((r) => setTimeout(r, 0));

async function start(handlers: Json = {}): Promise<void> {
  mockCommands({ mcp_server_status: () => status(), mcp_server_activity: () => [], mcp_server_answer: () => null, ...handlers });
  resetMcpServerStore();
  startMcpServerStore();
  await flush();
}

afterEach(() => {
  vi.useRealTimers();
  resetMcpServerStore();
  document.body.innerHTML = '';
});

describe('mcp-server store', () => {
  it('merges the first read with events already received, by seq, newest 100 kept', async () => {
    let release: (rows: Json[]) => void = () => {};
    await start({ mcp_server_activity: () => new Promise((r) => (release = r)) });
    await emitEvent('mcp-server://activity', row(150));
    release(Array.from({ length: 150 }, (_, i) => row(i + 1)));
    await flush();
    const seqs = get(mcpActivity).map((r) => r.seq);
    expect(seqs).toHaveLength(100);
    expect(seqs[0]).toBe(51);
    expect(seqs.at(-1)).toBe(150);
  });

  it('keeps a status event that arrived before the first read answered', async () => {
    let release: (s: Json) => void = () => {};
    await start({ mcp_server_status: () => new Promise((r) => (release = r)) });
    await emitEvent('mcp-server://status', status({ client: 'Cursor' }));
    release(status());
    await flush();
    expect(get(mcpStatus)?.client).toBe('Cursor');
  });

  it('starting twice listens once', async () => {
    await start();
    startMcpServerStore();
    await flush();
    await emitEvent('mcp-server://activity', row(1));
    expect(calls('mcp_server_activity')).toHaveLength(1);
    expect(get(mcpActivity)).toHaveLength(1);
  });

  it('holds a question while another modal is open', async () => {
    await start();
    const layer = document.body.appendChild(document.createElement('div'));
    const release = holdModal(layer, layer, () => {});
    await emitEvent('mcp-server://ask', ask('a1'));
    await new Promise((r) => setTimeout(r, 150));
    expect(get(mcpAsk)).toBeNull();
    release();
    await vi.waitFor(() => expect(get(mcpAsk)?.id).toBe('a1'));
  });

  it('shows questions one at a time and drops one closed before it showed', async () => {
    await start();
    for (const id of ['a1', 'a2', 'a3']) await emitEvent('mcp-server://ask', ask(id));
    expect(get(mcpAsk)?.id).toBe('a1');
    await emitEvent('mcp-server://ask-closed', { id: 'a2' });
    await answerMcpAsk(true);
    expect(get(mcpAsk)?.id).toBe('a3');
    expect(calls('mcp_server_answer')).toEqual([{ id: 'a1', allow: true }]);
  });

  it('an answer to a question the server already closed reports nothing', async () => {
    const error = vi.spyOn(notify, 'error');
    await start({
      mcp_server_answer: () => {
        throw { code: 'mcp_server.not_found', message: 'Nothing found for a1.', detail: { id: 'a1' } };
      },
    });
    await emitEvent('mcp-server://ask', ask('a1'));
    await answerMcpAsk(false);
    expect(get(mcpAsk)).toBeNull();
    expect(error).not.toHaveBeenCalled();
    error.mockRestore();
  });
});
