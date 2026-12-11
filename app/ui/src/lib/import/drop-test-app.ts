// The whole App booted for the drop-to-import tests, with the WebView drop events replaced by
// `setDropBackend`: `emit` delivers an event to whatever handler the App registered.
// Built on the existing test infrastructure the spec names (the App backend double and the artboard batch).
import { render, waitFor } from '@testing-library/svelte';
import { tick } from 'svelte';
import { expect } from 'vitest';
import App from '../../App.svelte';
import type { WorkspaceTree_Serialize } from '../bindings';
import { artboardBatch } from '../components/import/import-m4c-batches';
import { appBackend, type Handlers } from '../../test/app-backend';
import { calls, mockCommands } from '../../test/ipc-mock';
import { setDropBackend, type DropEvent } from './drop';

const TREE: WorkspaceTree_Serialize = { root: '/w', name: 'Drop WS', read_only: false, nodes: [] } as never;

let handler: ((e: DropEvent) => void) | null = null;

/** Routes drop events to the handler the App registers, from now on. */
export function installDrop(): void {
  handler = null;
  setDropBackend(async (h) => {
    handler = h;
    return () => {
      if (handler === h) handler = null;
    };
  });
}

export function uninstallDrop(): void {
  setDropBackend(null);
  handler = null;
}

/** Delivers `e` as the WebView would (nothing when the App listens to none) and lets the UI settle. */
export async function emit(e: DropEvent): Promise<void> {
  handler?.(e);
  await tick();
  await Promise.resolve();
  await tick();
}

/** Boots the App on workspace `/w` (or on Welcome) with `import_preview_paths` answering the artboard batch. */
export async function mountApp(opts: { workspace?: boolean; extra?: Handlers } = {}) {
  const workspace = opts.workspace ?? true;
  const base = appBackend({ tree: TREE });
  mockCommands({
    ...base,
    window_bootstrap: (a: unknown) => ({
      ...(base.window_bootstrap!(a) as object),
      workspace: workspace ? '/w' : null,
    }),
    import_preview_paths: () => artboardBatch(),
    ...opts.extra,
  } as Handlers);
  const view = render(App);
  if (workspace) {
    await waitFor(() => expect(calls('workspace_open').length).toBeGreaterThan(0));
    await waitFor(() => expect(handler).not.toBeNull());
  } else {
    await waitFor(() => expect(document.querySelector('[data-testid="welcome"]')).not.toBeNull());
  }
  await tick();
  return view;
}

export const oneId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
export const allId = (id: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];
export const textOf = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

/** `import_preview_paths` calls since the mount (the only command a drop may send). */
export const previews = () => calls('import_preview_paths') as Array<{ paths: string[] }>;
