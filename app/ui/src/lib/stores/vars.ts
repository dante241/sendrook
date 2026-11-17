import { readable, type Readable } from 'svelte/store';
import type { VariableContext } from '../bindings';
import { ipc, listenWindow } from '../ipc';

/**
 * The variable context (`vars_context`) of request `requestId`, reloaded whenever the workspace
 * changes (variables, environments, active environment). An answer older than the one shown is
 * dropped, so out-of-order replies never roll the highlight back. `null` until the first answer.
 */
function context(requestId: string): Readable<VariableContext | null> {
  return readable<VariableContext | null>(null, (set) => {
    let current = -1;
    let stopped = false;
    const load = async () => {
      try {
        const ctx = await ipc.call('vars_context', { requestId });
        if (stopped || ctx.revision < current) return;
        current = ctx.revision;
        set(ctx);
      } catch {
        // Highlighting is advisory: keep the last context; the send path reports real problems.
      }
    };
    void load();
    const unlisten = listenWindow('workspace://changed', () => void load());
    return () => {
      stopped = true;
      void unlisten.then((stop) => stop());
    };
  });
}

export const vars: { context(requestId: string): Readable<VariableContext | null> } = { context };
