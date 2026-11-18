import { get } from 'svelte/store';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import type { VariableContext } from '../bindings';
import { vars } from './vars';

const REQ = '01HXVARSTORE000000000000R1';

function ctx(revision: number, value: string): VariableContext {
  return {
    request_id: REQ,
    revision,
    variables: [{ name: 'base', layer: 'environment', value, prompt: false, secret: false }],
    requests: [],
    issues: [],
  };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

let stops: (() => void)[] = [];
afterEach(() => {
  for (const stop of stops.splice(0)) stop();
});

function watch(requestId: string) {
  const seen: (VariableContext | null)[] = [];
  stops.push(vars.context(requestId).subscribe((v) => seen.push(v)));
  return seen;
}

describe('vars store', () => {
  it('loads the context of the request', async () => {
    mockCommands({ vars_context: () => ctx(1, 'a') });
    const seen = watch(REQ);
    expect(seen).toEqual([null]);
    await settle();
    expect(seen.at(-1)).toEqual(ctx(1, 'a'));
    expect(calls('vars_context')).toEqual([{ requestId: REQ }]);
  });

  it('reloads when the workspace changes', async () => {
    let n = 1;
    mockCommands({ vars_context: () => ctx(n, String(n)) });
    const seen = watch(REQ);
    await settle();
    n = 2;
    await emitEvent('workspace://changed', { tree: null, changed: [], removed: [], conflicts: [] });
    await settle();
    expect(seen.at(-1)).toEqual(ctx(2, '2'));
  });

  it('drops an answer older than the one shown', async () => {
    const replies = [ctx(5, 'new'), ctx(4, 'old')];
    mockCommands({ vars_context: () => replies.shift() });
    const seen = watch(REQ);
    await settle();
    await emitEvent('workspace://changed', { tree: null, changed: [], removed: [], conflicts: [] });
    await settle();
    expect(seen.at(-1)).toEqual(ctx(5, 'new'));
  });

  it('keeps the last context when loading fails', async () => {
    let fail = false;
    mockCommands({
      vars_context: () => {
        if (fail) throw { code: 'engine.internal', message: 'x', detail: {} };
        return ctx(1, 'a');
      },
    });
    const store = vars.context(REQ);
    stops.push(store.subscribe(() => {}));
    await settle();
    fail = true;
    await emitEvent('workspace://changed', { tree: null, changed: [], removed: [], conflicts: [] });
    await settle();
    expect(get(store)).toEqual(ctx(1, 'a'));
  });
});
