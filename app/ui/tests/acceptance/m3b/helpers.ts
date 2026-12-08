// Helpers shared by the M3B (secrets, auth, cookies, network, secret leaks) UI acceptance files. Everything
// goes through the DOM (`data-testid`, ARIA) and the mocked IPC of `../harness`; fixtures follow the M3B
// contract (M3B-CONTEXT "Mệnh đề" + `Hợp đồng:` of M3B-01-PLAN). New modules are reached through
// `import.meta.glob` so a missing module fails only the tests that need it.
//
// Clause → test coverage (UI side; Rust clauses live in the crates' `acceptance_m3b` targets):
//
// | Clause  | File              | Tests                                                                                                  |
// |---------|-------------------|--------------------------------------------------------------------------------------------------------|
// | AC-05.a | secrets.test.ts   | ac05_a_env_secret_column_saves_empty_value, ac05_a_globals_secret_column, ac05_a_item_config_secret_column |
// | AC-05.b | secrets.test.ts   | ac05_b_secret_value_masked_no_text_input, ac05_b_secret_set_once_password_input, ac05_b_value_not_kept_after_close |
// | AC-05.c | secrets.test.ts   | ac05_c_reveal_once_until_close, ac05_c_reveal_null_shows_translated_not_set, ac05_c_reveal_null_label_follows_vi |
// | AC-05.d | secrets.test.ts   | ac05_d_bulk_text_empty_value_keeps_secret_flag                                                         |
// | AC-05.e | secrets.test.ts   | ac05_e_locked_unlock_resends_once, ac05_e_cancel_does_not_resend, ac05_e_bad_passphrase_message_in_dialog |
// | AC-05.f | secrets.test.ts   | ac05_f_secrets_strings_en_vi, ac05_f_user_variable_name_verbatim                                       |
// | AC-05.g | —                 | [manual] visual                                                                                        |
// | AC-05.h | leaks.test.ts     | ac05_h_codemirror_secret_title_no_value, ac05_h_overlay_secret_label_en_vi                             |
// | AC-10.a | auth.test.ts      | ac10_a_request_tabs_order, ac10_a_auth_tab_lists_every_type, ac10_a_collection_dialog_has_no_inherit   |
// | AC-10.b | auth.test.ts      | ac10_b_basic_fields_request_edit, ac10_b_secret_fields_masked_with_overlay                             |
// | AC-10.c | auth.test.ts      | ac10_c_inherited_text_en, ac10_c_inherited_text_vi, ac10_c_inherited_open_owner_dialog, ac10_c_no_owner_no_auth |
// | AC-10.d | auth.test.ts      | ac10_d_item_config_auth_segment_saves                                                                  |
// | AC-10.e | auth.test.ts      | ac10_e_get_token_authorize_then_wait_status, ac10_e_status_shows_refresh, ac10_e_device_code_dialog, ac10_e_token_clear, ac10_e_error_toast, ac10_e_inherited_oauth2_authorizes_container_owner, ac10_e_container_dialog_oauth2_authorizes_container |
// | AC-10.f | auth.test.ts      | ac10_f_sent_origin_auth_and_cookie_jar_en, ac10_f_sent_origin_vi                                       |
// | AC-10.g | auth.test.ts      | ac10_g_auth_strings_en_vi (visual part [manual])                                                       |
// | AC-16.a | cookies.test.ts   | ac16_a_cookies_button_beside_send, ac16_a_palette_command_opens_dialog, ac16_a_disabled_without_workspace |
// | AC-16.b | cookies.test.ts   | ac16_b_rows_grouped_by_sorted_domain, ac16_b_edit_value_cookie_set_once, ac16_b_delete, ac16_b_clear_domain_confirm, ac16_b_clear_all_confirm |
// | AC-16.c | cookies.test.ts   | ac16_c_changed_event_reloads, ac16_c_stale_revision_toast_reload                                      |
// | AC-16.d | cookies.test.ts   | ac16_d_cookies_strings_en_vi (visual part [manual])                                                    |
// | AC-19.a | network.test.ts   | ac19_a_proxy_modes_and_enabled_fields, ac19_a_manual_proxy_saved_with_revision, ac19_a_pac_saved, ac19_a_proxy_password_only_for_user_without_password |
// | AC-19.b | network.test.ts   | ac19_b_ca_add_via_picker, ac19_b_ca_remove, ac19_b_cert_rows_add_remove, ac19_b_cert_passphrase_secret_set |
// | AC-19.c | network.test.ts   | ac19_c_stale_revision_toast_reload, ac19_c_network_strings_en_vi (visual part [manual])                 |
// | AC-21.e | leaks.test.ts     | ac21_e_overlay_leak_state_translated_title, ac21_e_codemirror_leak_class, ac21_e_leak_decorations_export, ac21_e_suggest_secret_name, ac21_e_quick_fix_env_default_extract_once, ac21_e_quick_fix_reloads_vars_context, ac21_e_quick_fix_globals_without_env, ac21_e_quick_fix_auth_field_name, ac21_e_quick_fix_error_toast |
// | AC-21.f | leaks.test.ts     | ac21_f_leak_tokens_contrast (light/dark × Increase Contrast), ac21_f_leak_tokens_declared_light_and_dark (visual part [manual]) |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { get, type Readable } from 'svelte/store';
import { expect } from 'vitest';
import {
  ID,
  arg,
  boot,
  bootWorkspace,
  byTestId,
  defaultRequests,
  envSnapshot,
  environment,
  errorInfo,
  localeSources,
  menuItems,
  one,
  openMenu,
  press,
  row,
  tr,
  userSettings,
  variable,
  type Json,
  type MenuItem,
} from '../harness';
import { find } from '../m2/helpers';
import { dialog } from '../m3/helpers';

export const ENV = {
  dev: '01HXACCEPTV0000000000000E1',
  prod: '01HXACCEPTV0000000000000E2',
} as const;

// ---------------------------------------------------------------- fixtures

/** M3B `Variable` flagged secret: the row never carries a value (`value: ""`). */
export function secretVar(key: string, patch: Json = {}): Json {
  return variable(key, '', { secret: true, ...patch });
}

/** M3B `NetworkSettings` (defaults: system proxy, nothing configured). */
export function network(patch: Json = {}): Json {
  return {
    proxy_mode: 'system',
    proxy_url: null,
    no_proxy: '',
    pac_url: null,
    ca_cert_paths: [],
    client_certs: [],
    ...patch,
  };
}

/** User settings carrying `network`. */
export function settingsWithNetwork(net: Json = {}, patch: Json = {}): Json {
  return userSettings({ network: network(net), ...patch });
}

/** M3B `VariableInfo`. */
export function info(name: string, layer: string, value: string | null, patch: Json = {}): Json {
  return { name, layer, value, prompt: false, secret: false, ...patch };
}

/** M3B `VariableContext` for `requestId`. */
export function varsCtx(requestId: string, variables: Json[], issues: Json[] = [], revision = 3): Json {
  return { request_id: requestId, revision, variables, requests: [], issues };
}

/** `secret.plaintext` issue at UTF-16 `start..end` of `field`. */
export function leakIssue(field: Json, start: number, end: number, kind: string, extra: Record<string, string> = {}): Json {
  return {
    field,
    start,
    end,
    diagnostic: {
      code: 'secret.plaintext',
      args: { kind, field: String(field.type), ...extra },
      message: 'secret.plaintext message',
    },
  };
}

/** M3B `CookieRow`. */
export function cookie(domain: string, name: string, value: string, patch: Json = {}): Json {
  return {
    domain,
    path: '/',
    name,
    value,
    expires: null,
    secure: false,
    http_only: false,
    same_site: null,
    host_only: true,
    persistent: false,
    ...patch,
  };
}

/** M3B `TokenInfo`. */
export function tokenInfo(patch: Json = {}): Json {
  return {
    token_type: 'Bearer',
    scope: null,
    expires_at: '2030-01-02T03:04:05Z',
    has_refresh: false,
    ...patch,
  };
}

/** M3B `Auth::Oauth2` with the given grant. */
export function oauth2(grant: string, patch: Json = {}): Json {
  return {
    type: 'oauth2',
    grant,
    token_url: 'http://127.0.0.1:9/token',
    auth_url: 'http://127.0.0.1:9/authorize',
    device_url: 'http://127.0.0.1:9/device',
    client_id: 'cid',
    pkce: true,
    client_auth: 'basic',
    add_to: 'header',
    auto_refresh: true,
    ...patch,
  };
}

/** Dev (`token` plain `abc`, `base`), Prod; globals `host`; Dev active; revision 3. */
export function secretWorld(patch: Json = {}): Json {
  return envSnapshot({
    environments: [
      environment(ENV.dev, 'dev', [variable('token', 'abc'), variable('base', 'https://dev')]),
      environment(ENV.prod, 'Prod', [variable('base', 'https://prod')]),
    ],
    globals: [variable('host', 'api.x')],
    active: ENV.dev,
    revision: 3,
    ...patch,
  });
}

// ---------------------------------------------------------------- M3B command handlers

/** Mutable state behind the M3B commands; tests read it after acting. */
export interface M3bState {
  requests: Record<string, Json>;
  /** `{variables, headers, auth}` per container id. */
  configs: Record<string, Json>;
  cookies: Json;
  /** `InheritedAuth` per request id. */
  inheritedAuth: Record<string, Json>;
  /** `auth_oauth2_token_get` answer per owner id. */
  tokens: Record<string, Json | null>;
  /** The harness world (`boot().world` once booted): env revision and env snapshot live there. */
  world: Json;
}

export interface M3bOptions {
  requests?: Record<string, Json>;
  configs?: Record<string, Json>;
  cookies?: Json;
  inheritedAuth?: Record<string, Json>;
  tokens?: Record<string, Json | null>;
  envSnapshot?: Json;
  /** Other harness `World` fields (settings, varsContexts, …). */
  world?: Json;
  /** Replaces any handler below or of the harness. */
  extra?: Record<string, (a: Json) => unknown>;
}

/**
 * Handlers for the M3B commands plus `request_get`/`request_edit` and `item_config_*` that understand
 * `Auth`; `patch` goes to `bootWorkspace`/`boot`, then `state.world` must be set to the booted world
 * (`bootM3b` does both).
 */
export function m3bWorld(opts: M3bOptions = {}): {
  state: M3bState;
  patch: Json;
} {
  const state: M3bState = {
    requests: opts.requests ?? defaultRequests(),
    configs: opts.configs ?? {},
    cookies: opts.cookies ?? { revision: 1, cookies: [] },
    inheritedAuth: opts.inheritedAuth ?? {},
    tokens: opts.tokens ?? {},
    world: null,
  };
  const patch: Json = {
    ...(opts.world ?? {}),
    requests: state.requests,
    envSnapshot: opts.envSnapshot ?? envSnapshot({ revision: 3 }),
  };
  state.world = patch;
  const revision = () => state.world.envSnapshot.revision as number;
  const field: Record<string, string> = {
    Url: 'url',
    Params: 'params',
    PathParams: 'path_params',
    Headers: 'headers',
    DisabledAutoHeaders: 'disabled_auto_headers',
    Body: 'body',
    Settings: 'settings',
    Name: 'name',
    Method: 'method',
    Description: 'description',
    Auth: 'auth',
  };
  const dirty = new Set<string>();
  const draft = (id: string) => ({
    request: state.requests[id],
    dirty: dirty.has(id),
    conflict: null,
  });
  const config = (id: string) => ({
    id,
    variables: state.configs[id]?.variables ?? [],
    headers: state.configs[id]?.headers ?? [],
    auth: state.configs[id]?.auth ?? { type: 'inherit' },
    revision: revision(),
  });
  const handlers: Record<string, (a: Json) => unknown> = {
    request_get: (a) => draft(a.id),
    request_edit: (a) => {
      const [kind, value] = Object.entries(a.edit)[0] as [string, Json];
      if (kind === 'Url') {
        state.requests[a.id] = {
          ...state.requests[a.id],
          url: String(value).split('?')[0],
        };
      } else if (field[kind]) {
        state.requests[a.id] = {
          ...state.requests[a.id],
          [field[kind]]: value,
        };
      }
      dirty.add(a.id);
      return draft(a.id);
    },
    item_config_get: (a) => config(a.id),
    item_config_set: (a) => {
      if (arg(a, 'expected_revision') !== revision()) throw errorInfo('vars.stale_revision');
      state.configs[a.id] = {
        variables: a.variables,
        headers: a.headers,
        auth: a.auth,
      };
      state.world.envSnapshot = {
        ...state.world.envSnapshot,
        revision: revision() + 1,
      };
      return config(a.id);
    },
    secret_set: () => null,
    secret_reveal: () => null,
    secret_unlock: () => null,
    secret_extract: (a) => draft(arg(a, 'request_id')),
    request_inherited_auth: (a) => state.inheritedAuth[a.id] ?? { auth: { type: 'none' }, owner: null },
    auth_oauth2_authorize: () => ({
      flow_id: 'flow-1',
      authorize_url: 'http://127.0.0.1:9/authorize?x=1',
      user_code: null,
      verification_uri: null,
      interval_secs: null,
    }),
    auth_oauth2_wait: () => tokenInfo(),
    auth_oauth2_cancel: () => null,
    auth_oauth2_token_get: (a) => state.tokens[arg(a, 'owner_id')] ?? null,
    auth_oauth2_token_clear: (a) => {
      state.tokens[arg(a, 'owner_id')] = null;
      return null;
    },
    cookie_list: () => state.cookies,
    cookie_set: (a) => {
      if (arg(a, 'expected_revision') !== state.cookies.revision) throw errorInfo('cookies.stale_revision');
      const r = a.row;
      const rest = state.cookies.cookies.filter((c: Json) => !(c.domain === r.domain && c.path === r.path && c.name === r.name));
      state.cookies = {
        revision: state.cookies.revision + 1,
        cookies: [...rest, r],
      };
      return state.cookies;
    },
    cookie_delete: (a) => {
      if (arg(a, 'expected_revision') !== state.cookies.revision) throw errorInfo('cookies.stale_revision');
      const rest = state.cookies.cookies.filter((c: Json) => !(c.domain === a.domain && c.path === a.path && c.name === a.name));
      state.cookies = { revision: state.cookies.revision + 1, cookies: rest };
      return state.cookies;
    },
    cookie_clear: (a) => {
      if (arg(a, 'expected_revision') !== state.cookies.revision) throw errorInfo('cookies.stale_revision');
      const rest = a.domain == null ? [] : state.cookies.cookies.filter((c: Json) => c.domain !== a.domain);
      state.cookies = { revision: state.cookies.revision + 1, cookies: rest };
      return state.cookies;
    },
    ...(opts.extra ?? {}),
  };
  patch.handlers = { ...(opts.world?.handlers ?? {}), ...handlers };
  return { state, patch };
}

/** Boots the app (with a workspace unless `workspace: false`) on an M3B world. */
export async function bootM3b(opts: M3bOptions = {}, bootOpts: { workspace?: boolean; darkScheme?: boolean } = {}): Promise<M3bState> {
  const { state, patch } = m3bWorld(opts);
  const booted = bootOpts.workspace === false ? await boot(patch, bootOpts) : await bootWorkspace(patch, bootOpts);
  state.world = booted.world;
  return state;
}

// ---------------------------------------------------------------- DOM

/** The control of `auth-field` `key` (the testid may sit on the control or on its wrapper). */
export function authField(key: string, root: ParentNode = document): HTMLInputElement {
  const el = byTestId('auth-field', root).find((f) => f.dataset.key === key);
  if (!el) throw new Error(`no auth-field ${key}`);
  if (el.matches('input, textarea, select')) return el as HTMLInputElement;
  const control = el.querySelector<HTMLInputElement>('input, textarea, select');
  if (!control) throw new Error(`auth-field ${key} has no control`);
  return control;
}

export async function waitAuthField(key: string, root: ParentNode = document): Promise<HTMLInputElement> {
  return waitFor(() => authField(key, root), { timeout: 3000 });
}

/** Picks `value` in a `<select>`. */
export async function choose(select: HTMLSelectElement, value: string): Promise<void> {
  if (!Array.from(select.options).some((o) => o.value === value)) throw new Error(`select has no option ${value}`);
  select.value = value;
  await fireEvent.change(select, { target: { value } });
}

/** The `template-overlay` attached to `input` (rendered next to it). */
export function overlayOf(input: HTMLElement): HTMLElement | undefined {
  return byTestId('template-overlay').find((o) => o.parentElement?.contains(input));
}

/** Configure… entry of a sidebar container → `item-config-dialog`. */
export async function configure(id: string): Promise<HTMLElement> {
  const { menu } = await openMenu(await row(id));
  const entry = menuItems(menu).find((i: MenuItem) => i.id === 'configure' || i.id === 'ctx-configure');
  if (!entry) throw new Error(`no configure entry for ${id}`);
  await entry.action();
  return dialog('item-config-dialog');
}

/** Buttons of the dialog's own section switch (Variables / Headers / Auth), not a KvTable toggle. */
export function sections(dlg: HTMLElement): HTMLElement[] {
  const group = Array.from(dlg.querySelectorAll<HTMLElement>('.segmented, [role="group"], [role="radiogroup"], [role="tablist"]')).find(
    (g) => !g.closest('[data-testid="kv-table"]') && g.querySelectorAll('button, [role="tab"], [role="radio"]').length >= 2,
  );
  if (!group) throw new Error('no section switch');
  return Array.from(group.querySelectorAll<HTMLElement>('button, [role="tab"], [role="radio"]'));
}

/** Closes a dialog with Escape (falling back to its close/cancel button) and waits until it is gone. */
export async function closeDialog(testid: string): Promise<void> {
  const dlg = one(testid);
  if (!dlg) return;
  press('Escape', {}, dlg.querySelector('input, button, textarea, select') ?? dlg);
  try {
    await waitFor(() => expect(one(testid)).toBeNull(), { timeout: 500 });
    return;
  } catch {
    // fall through
  }
  const close = Array.from(dlg.querySelectorAll<HTMLButtonElement>('button')).find((b) =>
    /close|cancel|đóng|huỷ|hủy/i.test(`${b.dataset.testid ?? ''} ${b.getAttribute('aria-label') ?? ''} ${b.textContent ?? ''}`),
  );
  if (close) await fireEvent.click(close);
  await waitFor(() => expect(one(testid)).toBeNull(), { timeout: 2000 });
}

/** KvTable row `key` under `root`. */
export async function kvRow(root: ParentNode, key: string): Promise<HTMLElement> {
  return waitFor(
    () => {
      const r = byTestId('kv-row', root).find((el) => el.dataset.key === key);
      if (!r) throw new Error(`no kv-row ${key}`);
      return r;
    },
    { timeout: 3000 },
  );
}

/** Text a node offers to a sighted or AT user: text, input values, title and aria-label. */
export function visibleText(root: Element): string {
  const values = Array.from(root.querySelectorAll<HTMLInputElement>('input, textarea')).map((i) => i.value);
  const attrs = Array.from(root.querySelectorAll<HTMLElement>('[title], [aria-label]')).flatMap((e) => [
    e.title,
    e.getAttribute('aria-label') ?? '',
  ]);
  return [root.textContent ?? '', (root as HTMLElement).title ?? '', root.getAttribute('aria-label') ?? '', ...values, ...attrs].join(' ');
}

// ---------------------------------------------------------------- stores

/** JSON of the current value of every Svelte store exported by `src/lib/stores/*.ts`. */
export function storeDump(): string {
  // Test files are excluded at the glob: importing one would register its suites here.
  const modules = import.meta.glob(['/src/lib/stores/*.ts', '!/src/lib/stores/*.test.ts'], {
    eager: true,
  }) as Record<string, Json>;
  const out: string[] = [];
  for (const mod of Object.values(modules)) {
    for (const value of Object.values(mod)) {
      if (value && typeof (value as Readable<unknown>).subscribe === 'function') {
        try {
          out.push(safeJson(get(value as Readable<unknown>)));
        } catch {
          // a store that throws when read holds nothing we can see
        }
      }
    }
  }
  return out.join('\n');
}

function safeJson(v: unknown): string {
  const seen = new WeakSet<object>();
  return JSON.stringify(v, (_k, x) => {
    if (x instanceof Map) return Array.from(x.entries());
    if (x instanceof Set) return Array.from(x.values());
    if (x && typeof x === 'object') {
      if (seen.has(x)) return undefined;
      seen.add(x);
    }
    return x;
  });
}

/** Everything persisted in web storage. */
export function webStorage(): string {
  return [localStorage, sessionStorage].flatMap((s) => Object.keys(s).map((k) => `${k}=${s.getItem(k)}`)).join('\n');
}

// ---------------------------------------------------------------- locales

/** Message ids of `locales/<lang>/<file>`; `null` when the file does not exist. */
export function ftlIds(language: 'en' | 'vi', file: string): string[] | null {
  const entry = Object.entries(localeSources()).find(([path]) => path.endsWith(`/locales/${language}/${file}`));
  if (!entry) return null;
  return [...entry[1].matchAll(/^([A-Za-z][\w-]*)\s*=/gm)].map((m) => m[1]);
}

/** Every message id defined in `lang` (all files). */
export function allIds(language: 'en' | 'vi'): Set<string> {
  const ids = new Set<string>();
  for (const [path, source] of Object.entries(localeSources())) {
    if (!path.includes(`/locales/${language}/`)) continue;
    for (const m of source.matchAll(/^([A-Za-z][\w-]*)\s*=/gm)) ids.add(m[1]);
  }
  return ids;
}

/**
 * Ids of messages in `locales/<lang>/<file>` (every file when `file` is null) whose rendering with
 * `args` is non-empty and contained in `text`.
 */
export function messagesIn(language: 'en' | 'vi', text: string, args: Record<string, string> = {}, file: string | null = null): string[] {
  const hits: string[] = [];
  for (const [path, source] of Object.entries(localeSources())) {
    if (!path.includes(`/locales/${language}/`)) continue;
    if (file && !path.endsWith(`/${file}`)) continue;
    for (const m of source.matchAll(/^([A-Za-z][\w-]*)\s*=/gm)) {
      let rendered: string;
      try {
        rendered = tr(language, m[1], args).trim();
      } catch {
        continue; // needs an argument this caller cannot know
      }
      if (rendered.length >= 3 && rendered !== m[1] && text.includes(rendered)) hits.push(m[1]);
    }
  }
  return hits;
}

/** Asserts `file` exists in en and vi with the same message ids. */
export function expectLocaleParity(file: string): void {
  const en = ftlIds('en', file);
  const vi = ftlIds('vi', file);
  expect(en, `locales/en/${file}`).not.toBeNull();
  expect(vi, `locales/vi/${file}`).not.toBeNull();
  expect(en!.length).toBeGreaterThan(0);
  expect([...vi!].sort()).toEqual([...en!].sort());
}

/** Asserts every id of `locales/en/<file>` also exists somewhere in vi. */
export function expectEnKeysInVi(file: string): void {
  const en = ftlIds('en', file) ?? [];
  const vi = allIds('vi');
  expect(en.filter((id) => !vi.has(id))).toEqual([]);
}

/** Waits for `testid` and returns it (alias kept short for the test files). */
export const el = find;

export { ID };
