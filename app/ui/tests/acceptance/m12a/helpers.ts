// Helpers of the assistant acceptance files: the assistant Fixture GUI as mocked IPC. The main window has
// `Post JSON` (POST https://httpbin.org/post) sent with a 200 answer, Anthropic configured with model
// `claude-sonnet-4-5` and a saved key. `ai_prepare` answers with the five-line mockup preview (two values
// masked); `ai_send` stays pending until a test emits a terminating `ai://<streamId>` event, the way the app
// command resolves only after its last event. Every `plugin:event|listen` and command is recorded in one
// ordered log so a test can see that the listener came first. Other helpers boot the Settings window on its
// Assistant section with a gateway (`https://ai-gateway.example.com`, bearer, `X-Tenant: team-a`). The
// panel and the section load when a test runs, so these files compile before they exist. Lookups use
// `data-testid`, role and Fluent text only.

import { cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { expect } from 'vitest';
import {
  ID,
  appInfo,
  arg,
  boot,
  bootWorkspace,
  byTestId,
  callCount,
  calls,
  clipboard,
  defaultRequests,
  emitEvent,
  errorInfo,
  ipcLog,
  lastCall,
  one,
  press,
  request,
  responseView,
  showResponse,
  shown,
  tr,
  typeInto,
  userSettings,
  type Json,
  type World,
} from '../harness';
import { find, load, settle, text } from '../m4r/helpers';

export {
  ID,
  arg,
  byTestId,
  callCount,
  clipboard,
  emitEvent,
  errorInfo,
  find,
  ipcLog,
  lastCall,
  load,
  one,
  press,
  settle,
  shown,
  text,
  tr,
  typeInto,
  userSettings,
  type Json,
};

type Handler = (args: Json) => unknown;

export function all(id: string, root: ParentNode = document): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
}

/** Arguments of every call of `cmd` since the last boot, oldest first. */
export function callsOf(cmd: string): Json[] {
  return calls(cmd as never) as Json[];
}

/** The en/vi text of error or warning `code` (`errors.ftl`, first `.` → `-`). */
export function codeText(lang: string, code: string, args: Record<string, string | number> = {}): string {
  return tr(lang, code.replace('.', '-'), args);
}

// ---------------------------------------------------------------- settings

export const SONNET = 'claude-sonnet-4-5';
export const HAIKU = 'claude-haiku-4-5';
export const GATEWAY_BASE = 'https://ai-gateway.example.com';
export const GATEWAY_HOST = 'ai-gateway.example.com';

/** `UserSettings` with `ai` set (`ai` absent = assistant off, as the engine writes it). */
export function settingsWithAi(ai: Json | null): Json {
  const base = userSettings({ onboarding_seen: true });
  return ai === null ? base : { ...base, ai };
}

/** The `assistant` screen: Anthropic with one model. */
export function anthropicAi(patch: Json = {}): Json {
  return { provider: 'anthropic', anthropic: { models: [SONNET] }, ...patch };
}

/** The `settings-assistant` screen: the gateway with two models and idle 60. */
export function gatewayAi(patch: Json = {}): Json {
  return {
    provider: 'gateway',
    gateway: { base_url: GATEWAY_BASE, auth_scheme: 'bearer', custom_headers: { 'X-Tenant': 'team-a' }, models: [SONNET, HAIKU] },
    stream_idle_timeout_sec: 60,
    ...patch,
  };
}

// ---------------------------------------------------------------- request and response

export const POST_JSON = ID.list;
export const SNAPSHOT = '01HXACCEPTS0000000000000S1';
export const QUESTION = 'Write assertions for this response';

export const OLD_ASSERTION = { target: { kind: 'header', name: 'Content-Type' }, op: 'contains', expected: 'json', enabled: true };
export const OLD_SCRIPT = 'sr.test("ok", () => true);';

/** `Post JSON` with one assertion and a post-response script already there. */
export function postJson(): Json {
  return request(POST_JSON, 'Post JSON', 'POST', 'https://httpbin.org/post', {
    headers: [{ key: 'X-Api-Key', value: 'k-header-1', enabled: true }],
    auth: { type: 'bearer', token: '{{token}}' },
    body: { type: 'raw', lang: 'json', text: '{"name":"Sendrook","password":"pw-1"}' },
    assertions: [OLD_ASSERTION],
    scripts: { pre_request: '', post_response: OLD_SCRIPT },
  });
}

/** A `TestResult` (`source` assertion unless given). */
export function testResult(name: string, passed: boolean, source: 'script' | 'assertion' = 'assertion'): Json {
  return { name, passed, error: passed ? null : `${name} failed`, source, owner: 'Post JSON', elapsed_us: 10, reason: null };
}

/** The 200 answer of `Post JSON` (`patch` sets status, tests…). */
export function postResponse(patch: Json = {}): Json {
  return responseView({
    status: 200,
    reason: 'OK',
    url: 'https://httpbin.org/post',
    snapshot_id: SNAPSHOT,
    bodyText: '{"json":{"name":"Sendrook","email":"team@example.com","roles":["admin"]}}',
    headers: [['Content-Type', 'application/json']],
    ...patch,
  });
}

// ---------------------------------------------------------------- previews

export const CONTEXT_TEXT = [
  'POST https://httpbin.org/post',
  'Authorization: Bearer ***',
  'X-Api-Key: ***',
  '{"name":"Sendrook","email":"team@example.com",…}',
  '→ 200 OK, 1.2 KB body',
].join('\n');

export const BODY_TEXT = JSON.stringify(
  { model: SONNET, max_tokens: 4096, stream: true, messages: [{ role: 'user', content: `${CONTEXT_TEXT}\n\n${QUESTION}` }] },
  null,
  2,
);

/** `AiPreview` of the `assistant` screen. */
export function anthropicPreview(patch: Json = {}): Json {
  return {
    preview_id: 'pv-1',
    provider: 'anthropic',
    model: SONNET,
    endpoint: 'https://api.anthropic.com/v1/messages',
    headers: [
      ['content-type', 'application/json'],
      ['accept', 'text/event-stream'],
      ['anthropic-version', '2023-06-01'],
      ['x-api-key', '***'],
    ],
    context_text: CONTEXT_TEXT,
    body_text: BODY_TEXT,
    masked_count: 2,
    bytes: BODY_TEXT.length,
    conversation_id: null,
    round: 0,
    appended_text: '',
    ...patch,
  };
}

export const GATEWAY_HEADERS: [string, string][] = [
  ['content-type', 'application/json'],
  ['accept', 'text/event-stream'],
  ['anthropic-version', '2023-06-01'],
  ['authorization', '***'],
  ['X-Tenant', 'team-a'],
];

/** `AiPreview` of a gateway: the routing header keeps its value, the key is `***`. */
export function gatewayPreview(patch: Json = {}): Json {
  return anthropicPreview({
    preview_id: 'pv-gw',
    provider: 'gateway',
    endpoint: `${GATEWAY_BASE}/v1/messages`,
    headers: GATEWAY_HEADERS,
    ...patch,
  });
}

// ---------------------------------------------------------------- results and artifacts

export const REPLY_TEXT = 'Here are three checks based on the body you received:';

/** The three mockup rows. */
export const NEW_ASSERTIONS = [
  { target: { kind: 'status' }, op: 'eq', expected: '200', enabled: true },
  { target: { kind: 'json_path', path: '$.json.email' }, op: 'matches', expected: '.+@.+', enabled: true },
  { target: { kind: 'json_path', path: '$.json.roles' }, op: 'contains', expected: 'admin', enabled: true },
];

export const ASSERTIONS_COPY = JSON.stringify(NEW_ASSERTIONS, null, 2);

function artifact(kind: 'request' | 'assertions' | 'test', patch: Json): Json {
  return { type: 'artifact', kind, raw: '', copy_text: '', request: null, assertions: [], results: [], script: null, problems: [], ...patch };
}

/** The assertions card of the mockup, every row passing on the snapshot. */
export function assertionsArtifact(patch: Json = {}): Json {
  return artifact('assertions', {
    raw: '```sendrook-assertions\n' + JSON.stringify(NEW_ASSERTIONS) + '\n```',
    copy_text: ASSERTIONS_COPY,
    assertions: NEW_ASSERTIONS,
    results: [
      testResult('Status == 200', true),
      testResult('$.json.email matches .+@.+', true),
      testResult('$.json.roles contains "admin"', true),
    ],
    ...patch,
  });
}

export const UUID_DRAFT_ID = '01HXACCEPTR000000000000UU1';
export const UUID_CURL = "curl 'http://127.0.0.1:8080/uuid' -H 'Accept: application/json'";

/** A request card: `GET uuid`. */
export function requestArtifact(patch: Json = {}): Json {
  return artifact('request', {
    raw: '```sendrook-request\n' + UUID_CURL + '\n```',
    copy_text: UUID_CURL,
    request: request(UUID_DRAFT_ID, 'GET uuid', 'GET', 'http://127.0.0.1:8080/uuid', { headers: [{ key: 'Accept', value: 'application/json', enabled: true }] }),
    ...patch,
  });
}

export const TEST_CODE = 'sr.test("has email", () => sr.expect(sr.response.json().json.email).toContain("@"));';

/** A test card. */
export function testArtifact(patch: Json = {}): Json {
  return artifact('test', { raw: '```js\n' + TEST_CODE + '\n```', copy_text: TEST_CODE, script: TEST_CODE, ...patch });
}

/** `AiResult` with the reply text first, then `segments`. */
export function aiResult(segments: Json[] = [assertionsArtifact()], textOut = REPLY_TEXT): Json {
  return { text: textOut, segments: [{ type: 'text', text: textOut }, ...segments], warnings: [] };
}

// ---------------------------------------------------------------- fake backend

export interface AiBackend {
  /** What `ai_key_state` answers (an `ErrorInfo` is thrown). */
  keyState: boolean | Json;
  /** What `ai_prepare` answers (an `ErrorInfo` is thrown). */
  preview: Json;
  /** What `ai_models` answers (an `ErrorInfo` is thrown). */
  models: Json;
  /** What `ai_test_connection` answers (an `ErrorInfo` is thrown). */
  connection: Json;
  /** Settings served and written by `settings_get` / `settings_set`. */
  settings: Json;
  revision: number;
  /** The request drafts by id (`request_get` / `request_edit` / `ai_open_request`). */
  drafts: Record<string, Json>;
}

export const ai: AiBackend = fresh();

function fresh(): AiBackend {
  return {
    keyState: true,
    preview: anthropicPreview(),
    models: { discovered: [], configured: [], warnings: [] },
    connection: { model: 'm-1', status: 200 },
    settings: settingsWithAi(anthropicAi()),
    revision: 0,
    drafts: { [POST_JSON]: postJson() },
  };
}

/** Puts the fixture back (call before each boot). */
export function resetAi(patch: Partial<AiBackend> = {}): void {
  Object.assign(ai, fresh(), patch);
  pending = null;
  order.length = 0;
}

const isError = (v: Json): boolean => v !== null && typeof v === 'object' && typeof v.code === 'string' && 'detail' in v;
const answer = (v: Json): Json => {
  if (isError(v)) throw v;
  return v;
};

interface PendingSend {
  streamId: string;
  resolve: () => void;
}

let pending: PendingSend | null = null;

/** `ai_send` calls, `ai://` listeners and every other command, in the order the UI made them. */
export const order: string[] = [];

/** Records listens and commands in `order` (after `boot`, which replaces the IPC). */
function recordOrder(): void {
  const internals = (window as Json).__TAURI_INTERNALS__;
  const invoke = internals.invoke;
  internals.invoke = (cmd: string, args: Json, ...rest: unknown[]) => {
    if (cmd === 'plugin:event|listen') order.push(`listen:${args?.event}`);
    else if (!cmd.startsWith('plugin:')) order.push(cmd);
    return invoke(cmd, args, ...rest);
  };
}

function applyEdit(r: Json, edit: Json): Json {
  const [kind, value] = Object.entries(edit)[0] as [string, Json];
  const field: Record<string, string> = { Assertions: 'assertions', Scripts: 'scripts', Name: 'name', Url: 'url', Method: 'method', Headers: 'headers', Body: 'body' };
  return field[kind] ? { ...r, [field[kind]]: value } : r;
}

/** Valid idle timeout of `set_user_settings_checked`. */
function checkIdle(s: Json): void {
  const secs = s?.ai?.stream_idle_timeout_sec;
  if (secs !== undefined && (!Number.isInteger(secs) || secs < 1 || secs > 3600)) throw errorInfo('ai.timeout_invalid', { secs: String(secs) });
}

/** The AI commands plus settings and drafts over `ai`. */
export function aiHandlers(): Record<string, Handler> {
  const snapshot = () => ({ settings: ai.settings, revision: ai.revision });
  const draft = (id: string) => ({ request: ai.drafts[id] ?? defaultRequests()[id], dirty: false, conflict: null });
  return {
    settings_get: () => snapshot(),
    settings_set: (a) => {
      checkIdle(a.settings);
      ai.settings = a.settings;
      ai.revision += 1;
      const next = snapshot();
      queueMicrotask(() => void emitEvent('settings://changed', next));
      return next;
    },
    secret_set: (a) => {
      if (a.scope?.type === 'ai') ai.keyState = a.value !== '';
      return null;
    },
    window_open_settings: () => null,
    request_get: (a) => draft(a.id),
    request_edit: (a) => {
      ai.drafts[a.id] = applyEdit(ai.drafts[a.id] ?? defaultRequests()[a.id], a.edit);
      return { ...draft(a.id), dirty: true };
    },
    ai_key_state: () => answer(ai.keyState),
    ai_prepare: () => answer(ai.preview),
    ai_send: (a) =>
      new Promise<null>((resolve) => {
        pending = { streamId: String(arg(a, 'stream_id')), resolve: () => resolve(null) };
      }),
    ai_cancel: (a) => {
      const id = String(arg(a, 'stream_id'));
      if (pending?.streamId === id) queueMicrotask(() => void finish({ type: 'cancelled', text: '' }));
      return pending?.streamId === id;
    },
    ai_open_request: (a) => {
      const r = { ...a.request, id: UUID_DRAFT_ID };
      ai.drafts[r.id] = r;
      return { request: r, dirty: true, conflict: null };
    },
    ai_models: () => answer(ai.models),
    ai_test_connection: () => answer(ai.connection),
  };
}

/** Unmounts the window a test rendered and resets the URL (an `afterEach`). */
export async function closeAll(): Promise<void> {
  cleanup();
  window.history.replaceState(null, '', '/');
  pending = null;
  await settle();
}

// ---------------------------------------------------------------- stream

/** The stream id of the pending `ai_send`. */
export async function streamId(): Promise<string> {
  return waitFor(() => {
    if (!pending) throw new Error('ai_send not called');
    return pending.streamId;
  });
}

/** A `delta` on the pending stream. */
export async function delta(textIn: string): Promise<void> {
  await emitEvent(`ai://${await streamId()}`, { type: 'delta', text: textIn });
  await settle();
}

/** A terminating event on the pending stream; `ai_send` resolves after it. */
async function finish(event: Json): Promise<void> {
  const p = pending;
  if (!p) return;
  await emitEvent(`ai://${p.streamId}`, event);
  pending = null;
  p.resolve();
  await settle();
}

export async function done(result: Json = aiResult()): Promise<void> {
  await streamId();
  await finish({ type: 'done', result });
}

export async function failed(error: Json): Promise<void> {
  await streamId();
  await finish({ type: 'failed', error });
}

// ---------------------------------------------------------------- main window

export interface MainOptions {
  /** `ai` of the settings (`null` = off). */
  ai?: Json | null;
  keyState?: boolean | Json;
  preview?: Json;
  /** The answer of `Post JSON`; `null` = not sent. */
  view?: Json | null;
  handlers?: Record<string, Handler>;
  patch?: Partial<World>;
}

/** Boots the main window over `ai` (reset here), opens `Post JSON` and shows `view`. */
export async function openMain(opts: MainOptions = {}): Promise<void> {
  resetAi({
    settings: settingsWithAi(opts.ai === undefined ? anthropicAi() : opts.ai),
    ...(opts.keyState === undefined ? {} : { keyState: opts.keyState }),
    ...(opts.preview === undefined ? {} : { preview: opts.preview }),
  });
  const requests = { ...defaultRequests(), [POST_JSON]: postJson() };
  await bootWorkspace({ requests, settings: ai.settings, handlers: { ...aiHandlers(), ...opts.handlers }, ...opts.patch });
  recordOrder();
  if (opts.view !== null) await showResponse(POST_JSON, opts.view ?? postResponse());
}

/** Toggles the panel with ⌘⇧A (Ctrl+Shift+A). */
export function toggleShortcut(): void {
  press('a', { mod: true, shift: true, code: 'KeyA' }, document.body);
}

/** Opens the panel with the shortcut. */
export async function openPanel(): Promise<HTMLElement> {
  toggleShortcut();
  return find('assistant-panel');
}

/** The input, textarea or select of `el` (itself or inside it). */
export function controlOf<T extends HTMLElement = HTMLInputElement>(el: HTMLElement, selector = 'input, textarea, select'): T {
  const c = el.matches(selector) ? el : el.querySelector<HTMLElement>(selector);
  if (!c) throw new Error(`${el.dataset.testid} has no ${selector}`);
  return c as T;
}

export function valueOf(el: HTMLElement): string {
  return (controlOf(el) as HTMLInputElement).value;
}

export function isDisabled(el: HTMLElement): boolean {
  const c = el.matches('button, input, textarea, select') ? el : el.querySelector<HTMLElement>('button, input, textarea, select') ?? el;
  return (c as HTMLButtonElement).disabled === true || c.getAttribute('aria-disabled') === 'true' || el.getAttribute('aria-disabled') === 'true';
}

/** Checks the checkbox of `el` when it is not. */
export async function tick(el: HTMLElement): Promise<void> {
  const box = controlOf<HTMLElement>(el, 'input[type="checkbox"], [role="checkbox"]');
  const on = box instanceof HTMLInputElement ? box.checked : box.getAttribute('aria-checked') === 'true';
  if (!on) await fireEvent.click(box);
  await settle();
}

/** Types `question` into the composer, optionally ticks Include response body, and presses Review and Send. */
export async function review(question = QUESTION, includeBody = true): Promise<void> {
  await typeInto(controlOf(await find('assistant-question'), 'input, textarea'), question);
  if (includeBody) await tick(await find('assistant-include-body'));
  await fireEvent.click(await find('assistant-review'));
  await waitFor(() => expect(callCount('ai_prepare')).toBeGreaterThan(0));
  await find('assistant-preview');
}

/** Presses Send under the preview and waits for `ai_send`. */
export async function send(): Promise<string> {
  await fireEvent.click(await find('assistant-send'));
  return streamId();
}

/** Asks, sends and finishes with `result`. */
export async function answered(result: Json = aiResult()): Promise<void> {
  await openPanel();
  await review();
  await send();
  await delta(REPLY_TEXT);
  await done(result);
}

/** The `<summary>` text of a disclosure. */
export function summaryOf(el: HTMLElement): string {
  return text(el.querySelector('summary'));
}

/** The artifact card of `kind`. */
export async function card(kind: 'request' | 'assertions' | 'test'): Promise<HTMLElement> {
  return waitFor(() => {
    const c = byTestId('assistant-artifact').find((e) => e.dataset.kind === kind);
    if (!c) throw new Error(`no ${kind} card`);
    return c;
  });
}

// ---------------------------------------------------------------- Settings window

/** Boots the Settings window over `ai` (reset here with `settings`) and opens its Assistant section. */
export async function openAssistantSettings(aiSettings: Json | null = gatewayAi(), patch: Partial<AiBackend> = {}): Promise<HTMLElement> {
  resetAi({ settings: settingsWithAi(aiSettings), ...patch });
  const { default: SettingsWindow } = await load<{ default: Json }>('SettingsWindow.svelte');
  window.history.replaceState(null, '', '/?view=settings');
  await boot({ label: 'settings', windowKey: 'settings', settings: ai.settings, info: appInfo({ platform: 'macos' }), handlers: aiHandlers() }, { app: SettingsWindow });
  await find('settings-window');
  await fireEvent.click(await find('settings-section-assistant'));
  return find('settings-assistant-provider');
}

/** The `ai` of the last `settings_set`. */
export function writtenAi(): Json {
  const s = lastCall('settings_set')?.settings;
  if (!s) throw new Error('no settings_set');
  return s.ai;
}

/** Every `settings_set` payload, as JSON text. */
export function settingsWrites(): string[] {
  return callsOf('settings_set').map((c) => JSON.stringify(c.settings));
}

/** The native `<select>` of a pop-up. */
export function selectOf(el: HTMLElement): HTMLSelectElement {
  return controlOf<HTMLSelectElement>(el, 'select');
}

export function optionTexts(el: HTMLElement): string[] {
  return Array.from(selectOf(el).options).map((o) => text(o));
}

/** Picks the option labelled `label` of a pop-up. */
export async function chooseText(el: HTMLElement, label: string): Promise<void> {
  const select = selectOf(el);
  const opt = Array.from(select.options).find((o) => text(o) === label);
  if (!opt) throw new Error(`no option ${label} in ${JSON.stringify(optionTexts(el))}`);
  select.value = opt.value;
  await fireEvent.change(select, { target: { value: opt.value } });
  await settle();
}

/** Types `value` into the field of `el` and leaves it (input, change, Enter, blur). */
export async function enter(el: HTMLElement, value: string): Promise<void> {
  const c = controlOf(el, 'input, textarea');
  await typeInto(c, value);
  await fireEvent.keyDown(c, { key: 'Enter' });
  await fireEvent.blur(c);
  await settle();
}
