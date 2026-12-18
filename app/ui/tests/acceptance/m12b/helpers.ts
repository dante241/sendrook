// Helpers of the MCP server acceptance files, over the assistant helpers of `../m12a`: the server status,
// activity rows and the permission ask as mocked IPC (`mcp_server_status`, `mcp_server_activity`,
// `mcp_server_answer`, `mcp_server_token`, `mcp_server_token_reset`), the main window with the panel and
// the Settings window on its Assistant section. The new card, sheet, Alert and section load when a test
// runs, so these files compile before they exist. Lookups use `data-testid`, role and Fluent text only.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { appInfo, boot, bootWorkspace, defaultRequests, emitEvent, type Json } from '../harness';
import {
  ai,
  aiHandlers,
  anthropicAi,
  callsOf,
  find,
  load,
  openPanel,
  POST_JSON,
  postJson,
  resetAi,
  settingsWithAi,
  settle,
} from '../m12a/helpers';

export { emitEvent };
export {
  ai,
  anthropicAi,
  arg,
  byTestId,
  callCount,
  callsOf,
  clipboard,
  closeAll,
  codeText,
  controlOf,
  enter,
  find,
  isDisabled,
  lastCall,
  one,
  openPanel,
  press,
  settle,
  shown,
  text,
  toggleShortcut,
  tr,
  typeInto,
  valueOf,
  type Json,
} from '../m12a/helpers';

export const TOKEN = 'tok_ABCdef0123456789-_ABCdef0123456789abcdef';
export const NEW_TOKEN = 'tok_ZYXwvu9876543210-_ZYXwvu9876543210zyxwvu';

/** `McpServerStatus` (running on 7731 with Claude Desktop unless patched). */
export function mcpStatus(patch: Json = {}): Json {
  return { state: 'running', port: 7731, addr: '127.0.0.1:7731', client: 'Claude Desktop', error: null, ...patch };
}

/** `McpServerStatus` of an error `code` with `args`. */
export function errorStatus(code: string, args: Record<string, string> = {}): Json {
  return mcpStatus({ state: 'error', addr: null, client: null, error: { code, args, message: `${code} message` } });
}

/** The McpAsk sample of the contract. */
export const ASK: Json = {
  id: 'a1',
  client: 'Claude Desktop',
  workspace: '/Users/me/Shop',
  request_name: 'Post JSON',
  method: 'POST',
  kind: 'http',
  environment: 'Dev',
  snippet: "curl -X POST 'http://127.0.0.1:5000/post?api_key=***' -H 'X-Api-Key: ***' -H 'Authorization: Bearer ***'",
  unsaved: true,
  in_app: false,
};

/** An `McpActivity` row with `seq`. */
export function activityRow(seq: number, patch: Json = {}): Json {
  return {
    seq,
    at_ms: 1_765_000_000_000 + seq * 1000,
    client: 'Claude Desktop',
    tool: 'list_collections',
    workspace: '/Users/me/Shop',
    request: null,
    outcome: 'ok',
    code: null,
    status: null,
    elapsed_ms: 12,
    in_app: false,
    ...patch,
  };
}

export interface McpBackend {
  status: Json;
  activity: Json[];
  token: string;
}

export const mcp: McpBackend = { status: mcpStatus(), activity: [], token: TOKEN };

/** Puts the server fixture back (`patch` applied). */
export function resetMcp(patch: Partial<McpBackend> = {}): void {
  Object.assign(mcp, { status: mcpStatus(), activity: [], token: TOKEN }, patch);
}

/** The five server commands over `mcp`. */
export function mcpHandlers(): Record<string, (a: Json) => unknown> {
  return {
    mcp_server_status: () => mcp.status,
    mcp_server_activity: () => mcp.activity,
    mcp_server_answer: () => null,
    mcp_server_token: () => mcp.token,
    mcp_server_token_reset: () => {
      mcp.token = NEW_TOKEN;
      return mcp.token;
    },
  };
}

/** `UserSettings` with `ai` and `mcp_server {enabled, port}`. */
export function settingsWithMcp(aiSettings: Json | null, enabled = true, port = 7731): Json {
  return { ...settingsWithAi(aiSettings), mcp_server: { enabled, port } };
}

export interface McpMainOptions {
  /** `ai` of the settings (`null` = off). */
  ai?: Json | null;
  keyState?: boolean | Json;
  status?: Json;
  activity?: Json[];
  enabled?: boolean;
  handlers?: Record<string, (a: Json) => unknown>;
}

/** Boots the main window (Claude configured unless `ai` says otherwise) with the server fixture. */
export async function openMcpMain(opts: McpMainOptions = {}): Promise<void> {
  resetMcp({ status: opts.status ?? mcpStatus(), activity: opts.activity ?? [] });
  const aiSettings = opts.ai === undefined ? anthropicAi() : opts.ai;
  resetAi({
    settings: settingsWithMcp(aiSettings, opts.enabled ?? true),
    ...(opts.keyState === undefined ? {} : { keyState: opts.keyState }),
  });
  const requests = { ...defaultRequests(), [POST_JSON]: postJson() };
  await bootWorkspace({ requests, settings: ai.settings, handlers: { ...aiHandlers(), ...mcpHandlers(), ...opts.handlers } });
}

/** Opens the panel and returns the MCP card. */
export async function openCard(): Promise<HTMLElement> {
  const panel = await openPanel();
  return find('mcp-server-card', panel);
}

/** The element with role `switch` of `el` (itself or inside it). */
export function switchOf(el: HTMLElement): HTMLElement {
  const s = el.getAttribute('role') === 'switch' ? el : el.querySelector<HTMLElement>('[role="switch"]');
  if (!s) throw new Error(`${el.dataset.testid} has no switch`);
  return s;
}

/** Emits `mcp-server://status` with `status` (and serves it from now on). */
export async function pushStatus(status: Json): Promise<void> {
  mcp.status = status;
  await emitEvent('mcp-server://status', status);
  await settle();
}

/** Emits `mcp-server://ask` with `ask`. */
export async function pushAsk(ask: Json = ASK): Promise<void> {
  await emitEvent('mcp-server://ask', ask);
  await settle();
}

/** The `{id, allow}` of every `mcp_server_answer` call. */
export function answers(): Json[] {
  return callsOf('mcp_server_answer').map((a) => ({ id: a.id, allow: a.allow }));
}

/** Boots the Settings window with the server fixture and opens its Assistant section. */
export async function openMcpSettings(opts: { status?: Json; enabled?: boolean; port?: number } = {}): Promise<HTMLElement> {
  resetAi({ settings: settingsWithMcp(anthropicAi(), opts.enabled ?? true, opts.port ?? 7731) });
  resetMcp({ status: opts.status ?? mcpStatus() });
  const { default: SettingsWindow } = await load<{ default: Json }>('SettingsWindow.svelte');
  window.history.replaceState(null, '', '/?view=settings');
  await boot(
    {
      label: 'settings',
      windowKey: 'settings',
      settings: ai.settings,
      info: appInfo({ platform: 'macos' }),
      handlers: { ...aiHandlers(), ...mcpHandlers() },
    },
    { app: SettingsWindow },
  );
  await find('settings-window');
  await fireEvent.click(await find('settings-section-assistant'));
  return find('settings-assistant-mcp');
}

/** The `mcp_server` of the last `settings_set`. */
export function writtenMcp(): Json {
  const all = callsOf('settings_set');
  const s = all[all.length - 1]?.settings;
  if (!s) throw new Error('no settings_set');
  return s.mcp_server;
}

/** Waits until `f` holds. */
export async function eventually(f: () => void): Promise<void> {
  await waitFor(f);
}
