// i18n of the MCP server strings. Every contract key is in en and vi with the en text the contract gives and
// a different vi text; no em dash in the locale files; the server's keys live under `assistant-mcp-`,
// `settings-assistant-mcp-`, `cli-mcp-` and `mcp_server-`, never as new `mcp-` keys (the MCP client's).
//
// | Clause  | Tests |
// | AC-30.a | ac30_a_* (`cargo test -p sendrook-i18n` and `vitest run src/lib/i18n` run in the gate) |
// | AC-30.b | ac30_b_* |

import { describe, expect, it } from 'vitest';
import { tr } from '../harness';
import { mustRead } from '../m4r/helpers';

function keys(ftl: string): string[] {
  return ftl
    .split('\n')
    .map((l) => /^([a-zA-Z][\w-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => !!k);
}

type Table = Record<string, [Record<string, string>, string]>;

/** Contract keys per file with sample args and the en text. */
const CONTRACT: Record<string, Table> = {
  assistant: {
    'assistant-mcp-title': [{}, 'MCP server'],
    'assistant-mcp-address': [{ port: '7731' }, '127.0.0.1:7731 · trusted workspaces only'],
    'assistant-mcp-off': [{}, 'Off'],
    'assistant-mcp-off-hint': [{}, "AI apps can't reach Sendrook"],
    'assistant-mcp-idle': [{}, 'No client connected'],
    'assistant-mcp-hint': [{}, 'Asks you before it sends any request'],
    'assistant-mcp-connected': [{ client: 'Cursor' }, 'Connected: Cursor'],
    'assistant-mcp-activity': [{}, 'Activity…'],
    'assistant-mcp-activity-title': [{}, 'MCP activity'],
    'assistant-mcp-activity-empty': [{}, 'No calls yet'],
    'assistant-mcp-col-time': [{}, 'Time'],
    'assistant-mcp-col-client': [{}, 'Client'],
    'assistant-mcp-col-tool': [{}, 'Tool'],
    'assistant-mcp-col-workspace': [{}, 'Workspace'],
    'assistant-mcp-col-request': [{}, 'Request'],
    'assistant-mcp-col-outcome': [{}, 'Outcome'],
    'assistant-mcp-col-status': [{}, 'Status'],
    'assistant-mcp-col-ms': [{}, 'ms'],
    'assistant-mcp-outcome': [{ outcome: 'denied' }, 'Denied'],
    'assistant-mcp-ask-title': [{ client: 'Claude Desktop' }, 'Claude Desktop wants to send a request'],
    'assistant-mcp-ask-workspace': [{ workspace: 'Shop' }, 'Workspace: Shop'],
    'assistant-mcp-ask-environment': [{ environment: 'Dev' }, 'Environment: Dev'],
    'assistant-mcp-ask-unsaved': [{}, 'Unsaved changes'],
    'assistant-mcp-ask-allow': [{}, 'Allow'],
    'assistant-mcp-ask-deny': [{}, 'Deny'],
    'assistant-mcp-notify-title': [{}, 'Sendrook'],
    'assistant-mcp-notify-body': [{ client: 'Cursor', request: 'Post JSON' }, 'Cursor wants to send Post JSON'],
  },
  settings: {
    'settings-assistant-mcp': [{}, 'MCP server'],
    'settings-assistant-mcp-enabled': [{}, 'Let AI apps use Sendrook'],
    'settings-assistant-mcp-port': [{}, 'Port'],
    'settings-assistant-mcp-token': [{}, 'Access token'],
    'settings-assistant-mcp-token-copy': [{}, 'Copy token'],
    'settings-assistant-mcp-token-reset': [{}, 'Reset token'],
    'settings-assistant-mcp-reset-confirm': [{}, 'Reset the token? Connected AI apps must use the new one.'],
    'settings-assistant-mcp-snippet-http': [{}, 'Claude Code (HTTP)'],
    'settings-assistant-mcp-snippet-desktop': [{}, 'Claude Desktop (stdio)'],
    'settings-assistant-mcp-copy': [{}, 'Copy'],
  },
  cli: {
    'cli-mcp-about': [{}, 'Serve Sendrook to AI apps over stdio (MCP)'],
    'cli-mcp-path': [{}, 'Workspace folder used when the app is not running'],
    'cli-mcp-fallback': [{ root: '/w' }, 'Serving read-only tools for /w'],
  },
  errors: {
    'mcp_server-port_in_use': [{ port: '7731' }, 'Port 7731 is already in use. Pick another port for the MCP server.'],
    'mcp_server-bind_failed': [{ port: '7731', reason: 'denied' }, 'The MCP server could not listen on port 7731: denied'],
    'mcp_server-port_invalid': [{ port: '80' }, "Port 80 can't be used. Pick a port from 1024 to 65535."],
    'mcp_server-token_unavailable': [{}, "No system keychain is available, so the MCP server can't keep its access token."],
    'mcp_server-token_rejected': [{}, 'Sendrook rejected the access token. Copy the current token from Settings, Assistant.'],
    'mcp_server-app_unreachable': [{ port: '7731' }, "The Sendrook app isn't reachable on port 7731."],
    'mcp_server-permission_denied': [{ request: 'Post JSON' }, 'You denied sending Post JSON.'],
    'mcp_server-permission_timeout': [{ request: 'Post JSON', seconds: '45' }, 'Nobody answered the request to send Post JSON within 45 seconds.'],
    'mcp_server-permission_unavailable': [{}, 'Sending needs an open Sendrook window to ask you first.'],
    'mcp_server-busy': [{}, 'Too many sends are waiting for your answer. Try again later.'],
    'mcp_server-kind_unsupported': [{ kind: 'websocket' }, "Requests of kind websocket can't be read or sent through the MCP server."],
    'mcp_server-not_found': [{ id: 'Nope' }, 'Nothing found for Nope.'],
    'mcp_server-invalid_arguments': [{ detail: 'x' }, 'Invalid arguments: x'],
  },
};

/** Keys that hold only proper names, numbers or units, where vi may equal en. */
const SAME_IN_VI = new Set(['assistant-mcp-title', 'assistant-mcp-col-ms', 'assistant-mcp-notify-title', 'settings-assistant-mcp', 'settings-assistant-mcp-snippet-http', 'settings-assistant-mcp-snippet-desktop']);

const OUTCOMES: [string, string][] = [
  ['ok', 'OK'],
  ['denied', 'Denied'],
  ['timeout', 'Timed out'],
  ['cancelled', 'Cancelled'],
  ['error', 'Error'],
];

/** The `mcp-` keys of `errors.ftl` before this work (the MCP client's). */
const CLIENT_ERROR_KEYS = [
  'mcp-spawn_failed',
  'mcp-server_exited',
  'mcp-http_status',
  'mcp-rpc_error',
  'mcp-arguments_invalid',
  'mcp-timeout',
  'mcp-version_unsupported',
  'mcp-message_too_large',
  'mcp-call_missing',
  'mcp-input_required',
  'mcp-list_truncated',
];

describe('AC-30.a keys', () => {
  it('ac30_a_every_contract_key_is_in_its_file_in_en_and_vi', () => {
    for (const lang of ['en', 'vi']) {
      for (const [file, table] of Object.entries(CONTRACT)) {
        const have = new Set(keys(mustRead(`locales/${lang}/${file}.ftl`)));
        for (const k of Object.keys(table)) expect(have.has(k), `${lang}/${file}.ftl lacks ${k}`).toBe(true);
      }
    }
  });

  it('ac30_a_contract_en_texts', () => {
    for (const table of Object.values(CONTRACT)) for (const [k, [args, en]] of Object.entries(table)) expect(tr('en', k, args), k).toBe(en);
  });

  it('ac30_a_outcome_labels', () => {
    for (const [outcome, en] of OUTCOMES) expect(tr('en', 'assistant-mcp-outcome', { outcome })).toBe(en);
  });

  it('ac30_a_vi_differs_from_en', () => {
    for (const table of Object.values(CONTRACT)) {
      for (const [k, [args]] of Object.entries(table)) {
        if (SAME_IN_VI.has(k)) continue;
        expect(tr('vi', k, args), k).not.toBe(tr('en', k, args));
      }
    }
  });

  it('ac30_a_address_port_has_no_thousands_separator', () => {
    for (const lang of ['en', 'vi']) expect(tr(lang, 'assistant-mcp-address', { port: '65535' })).toContain('127.0.0.1:65535');
  });
});

describe('AC-30.b Fluent files', () => {
  const FILES = ['assistant', 'settings', 'errors', 'cli'];

  it('ac30_b_no_em_dash', () => {
    for (const lang of ['en', 'vi']) {
      for (const file of FILES) expect(mustRead(`locales/${lang}/${file}.ftl`).includes('—'), `${lang}/${file}.ftl has an em dash`).toBe(false);
    }
  });

  it('ac30_b_no_new_mcp_keys', () => {
    for (const lang of ['en', 'vi']) {
      for (const file of ['assistant', 'settings', 'cli']) {
        const bad = keys(mustRead(`locales/${lang}/${file}.ftl`)).filter((k) => k.startsWith('mcp-'));
        expect(bad, `${lang}/${file}.ftl`).toEqual([]);
      }
      const errs = keys(mustRead(`locales/${lang}/errors.ftl`)).filter((k) => k.startsWith('mcp-'));
      expect(errs.filter((k) => !CLIENT_ERROR_KEYS.includes(k)), `${lang}/errors.ftl`).toEqual([]);
      const client = keys(mustRead(`locales/${lang}/mcp.ftl`)).filter((k) => /server|token|ask|activity/.test(k));
      expect(client, `${lang}/mcp.ftl`).toEqual([]);
    }
  });
});
