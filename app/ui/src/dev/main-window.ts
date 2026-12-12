// Steps shared by the fixture screens built on the main window: waiting for what the app renders,
// and the state every mockup of the window starts from.

import { get } from 'svelte/store';
import App from '../App.svelte';
import { rememberTab, type RequestTab } from '../lib/components/editor/request-tabs';
import { tabs } from '../lib/stores/tabs';
import type { FixtureContext } from './fixture';

/** The element matching `selector` once the app has rendered it (null after a few seconds). */
export async function shown<T extends HTMLElement = HTMLElement>(selector: string): Promise<T | null> {
  for (let i = 0; i < 60; i++) {
    const el = document.querySelector<T>(selector);
    if (el) return el;
    await new Promise((r) => setTimeout(r, 50));
  }
  return null;
}

/** Types `value` into `input` as the user would. */
export function typeInto(input: HTMLElement | null, value: string): void {
  if (!(input instanceof HTMLInputElement || input instanceof HTMLTextAreaElement)) return;
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

/** Folds the Auth collection in the sidebar, as every mockup shows it, once the tree is up. */
export async function foldAuth(ctx: FixtureContext): Promise<void> {
  const auth = await shown(`[data-testid="tree-row"][data-id="${ctx.data.ids.auth}"][aria-expanded="true"]`);
  auth?.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }));
}

/** Folds the `headers` object of the response body, as the mockups of the window show it. */
export async function foldResponseHeaders(): Promise<void> {
  const folds = '[data-testid="response-body"] button.fold[aria-expanded="true"]';
  await shown(folds);
  [...document.querySelectorAll<HTMLElement>(folds)].find((b) => b.parentElement?.textContent?.includes('"headers"'))?.click();
}

/** Focuses the URL field, as the mockups of the window show it. */
export function focusUrl(): void {
  document.querySelector<HTMLInputElement>('[data-testid="url-input"]')?.focus();
}

export interface MainWindowOptions {
  /** Section of the open request on display (Body when not given). */
  tab?: RequestTab;
  /** Sends the open request, then shows response tab `response` (`body` when not given). */
  send?: boolean;
  response?: 'body' | 'headers' | 'cookies' | 'sent' | 'timeline' | 'tests';
}

/**
 * Mounts the app on the sample workspace in the state its mockups start from: the Auth collection
 * folded, `Path parameter` in the preview tab after the open ones, the active request on `tab`
 * and, when asked, sent with the response on `response`.
 */
export async function openMainWindow(ctx: FixtureContext, opts: MainWindowOptions = {}): Promise<void> {
  const { ids } = ctx.data;
  rememberTab(ctx.data.activeTab, opts.tab ?? 'body');
  ctx.mount(App, {});
  await foldAuth(ctx);
  if (!(await shown(`[data-testid="tab"][data-request-id="${ctx.data.activeTab}"]`))) return;
  const active = get(tabs).active;
  tabs.openPreview(ids.pathParam);
  if (active) tabs.activate(active);
  if (!opts.send) return;
  (await shown('[data-testid="send-button"]'))?.click();
  const response = await shown(`[data-testid="resp-tab-${opts.response ?? 'body'}"]`);
  if (opts.response && opts.response !== 'body') response?.click();
}
