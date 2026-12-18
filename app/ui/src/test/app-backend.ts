// Backend double for booting the whole App in a test: a window bound to workspace `/w` showing `tree`,
// settings in `language`, no environments, examples or history. Tests override what they exercise.

import type { AiPreview_Serialize, WorkspaceTree_Serialize } from '../lib/bindings';
import type { CommandName } from '../lib/ipc';

type Json = any;
export type Handlers = Partial<Record<CommandName, (args: Json) => unknown>>;

export function userSettings(language: 'en' | 'vi' = 'en'): Json {
  return {
    language,
    theme: 'Light',
    editor_font: null,
    editor_font_size: 13,
    ui_zoom_pct: 100,
    layout: { orientation: 'Vertical', sidebar_visible: true, sidebar_px: 260, split_ratio: 0.5 },
    defaults: {},
    ca_cert_path: null,
    display_limit_bytes: 2097152,
    allow_outside_workspace: false,
    recent_workspaces: ['/w'],
    history: { max_days: 30, max_entries: 5000, max_body_bytes: 1_048_576, per_request: 10 },
  };
}

/** A preview of a plain question to Ollama, outside agent mode. */
export function samplePreview(): AiPreview_Serialize {
  return {
    preview_id: 'pv-sample',
    provider: 'ollama',
    model: 'llama3',
    endpoint: 'http://localhost:11434/api/chat',
    headers: [['content-type', 'application/json']],
    context_text: '',
    body_text: '{}',
    masked_count: 0,
    bytes: 2,
    conversation_id: null,
    round: 0,
    appended_text: '',
  };
}

export function appBackend(opts: { label?: string; tree: WorkspaceTree_Serialize; language?: 'en' | 'vi' }, extra: Handlers = {}): Handlers {
  const settings = userSettings(opts.language);
  const request = (id: string) => ({ id, name: 'Request', method: 'GET', url: 'https://api.x' });
  return {
    app_info: () => ({
      version: '0.1.0',
      system_locale: 'en-US',
      settings_path: '/data/settings.json',
      data_dir: '/data',
      data_dir_warnings: [],
      history_error: null,
      startup_ms: 1,
      settings_error: null,
      platform: 'linux',
      appearance: null,
    }),
    app_data_dir_notice: () => null,
    settings_get: () => ({ settings, revision: 0 }),
    window_bootstrap: () => ({
      label: opts.label ?? 'main',
      window_key: opts.label ?? 'main',
      workspace: '/w',
      tabs: [],
      active_tab: null,
      secondary_tab: null,
      settings: { settings, revision: 0 },
      transfer_id: null,
      startup_workspace: null,
    }),
    window_ready: () => null,
    workspace_open: () => ({ tree: opts.tree, warnings: [] }),
    workspace_tree: () => opts.tree,
    workspace_recent: () => ['/w'],
    workspace_local_get: () => ({ tabs: [], focused_pane: 'primary' }),
    workspace_local_set: () => null,
    workspace_dirty: () => [],
    env_list: () => ({ environments: [], globals: [], active: null, revision: 1 }),
    request_get: ({ id }: Json) => ({ request: request(id), dirty: false, conflict: null }),
    request_auto_headers: () => [],
    request_inherited_headers: () => [],
    request_inherited_auth: () => ({ auth: { type: 'none' }, owner: null }),
    example_list: () => [],
    history_list: () => ({ entries: [], next: null, revision: 1 }),
    response_close: () => null,
    plugin_list: () => ({ plugins: [], auth_types: [], functions: [], limits: { timeout_ms: 5000, memory_bytes: 67108864 }, warnings: [] }),
    // No assistant key; a test that prepares or sends overrides these.
    ai_key_state: () => false,
    ai_prepare: () => {
      throw { code: 'engine.internal', message: 'engine.internal message', detail: {} };
    },
    ai_send: () => {
      throw { code: 'engine.internal', message: 'engine.internal message', detail: {} };
    },
    ai_continue: () => samplePreview(),
    ai_conversation_end: () => true,
    // MCP server off with no activity; a test of the card or the alert overrides these.
    mcp_server_status: () => ({ state: 'off', port: 7731, addr: null, client: null, error: null }),
    mcp_server_activity: () => [],
    ...extra,
  };
}
