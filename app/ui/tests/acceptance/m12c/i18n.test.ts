// i18n of the agent strings. Every contract key of `assistant.ftl` and the seven new `ai-*` error keys are in
// en and vi with the en text of the contract; vi differs from en except the mode name "Agent"; the touched
// files have no em dash; no `mcp-` key was added since the phase base; en and vi hold the same keys.
//
// | Topic  | Tests     |
// | keys   | ac36_a_* |
// | parity | ac36_b_* (`cargo test -p sendrook-i18n` runs in the gate) |

import { describe, expect, it } from 'vitest';
import { localeSources, tr } from '../harness';
import { mustRead } from '../m4r/helpers';

function keys(ftl: string): string[] {
  return ftl
    .split('\n')
    .map((l) => /^([a-zA-Z][\w-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => !!k);
}

/** Contract keys per file with args and the en text. */
const CONTRACT: Record<string, Record<string, [Record<string, string>, string]>> = {
  assistant: {
    'assistant-agent-toggle': [{}, 'Agent'],
    'assistant-agent-toggle-tooltip': [{}, 'Let the assistant use your workspace tools'],
    'assistant-agent-client': [{}, 'Sendrook Assistant'],
    'assistant-agent-new': [{}, 'New conversation'],
    'assistant-agent-continue': [{}, 'Continue'],
    'assistant-agent-review-title': [{ provider: 'Claude' }, 'Send tool results to Claude'],
    'assistant-agent-step-list_workspaces': [{}, 'Listed workspaces'],
    'assistant-agent-step-list_collections': [{ workspace: 'Shop' }, 'Listed requests in Shop'],
    'assistant-agent-step-get_request': [{ request: 'POST Login' }, 'Read POST Login'],
    'assistant-agent-step-send_request': [{ request: 'POST Login', status: '200' }, 'Sent POST Login → 200'],
    'assistant-agent-step-running': [{}, 'Working…'],
    'assistant-agent-waiting-allow': [{}, 'Waiting for your answer…'],
    'assistant-agent-step-denied': [{}, 'Denied by you'],
    'assistant-agent-step-cancelled': [{}, 'Stopped'],
    'assistant-agent-details': [{}, 'Details'],
    'assistant-agent-step-unknown_tool': [{ tool: 'drop_db' }, 'Unknown tool drop_db'],
    'assistant-agent-step-invalid_params': [{ message: 'bad' }, 'The tool input was not valid: bad'],
  },
  errors: {
    'ai-tools_unavailable': [{}, 'Agent mode is not available here.'],
    'ai-tools_unsupported': [{ model: 'm1' }, 'The model m1 does not accept tools. Turn Agent off or choose another model.'],
    'ai-agent_round_limit': [{ max: '8' }, 'The assistant stopped after 8 steps. Ask again to continue.'],
    'ai-conversation_too_long': [{ limit: '524288' }, 'This conversation is too long to send (over 524288 bytes). Start a new conversation.'],
    'ai-conversation_missing': [{}, 'This conversation has ended. Start a new conversation.'],
    'ai-tool_args_too_long': [{ limit: '65536' }, 'The model sent tool input over 65536 bytes; nothing was run.'],
    'ai-tool_calls_limit': [{ max: '4' }, 'The model asked for more than 4 tools at once; the rest were skipped.'],
  },
};

/** The mode name, the same word in vi. */
const SAME_IN_VI = new Set(['assistant-agent-toggle']);

/** Every `mcp-` key of `locales/{en,vi}` at the phase base (the MCP client's). */
const BASE_MCP_KEYS = (
  'mcp-arguments_invalid mcp-call-tool mcp-call_missing mcp-cap-prompts mcp-cap-resources mcp-cap-tools mcp-capabilities ' +
  'mcp-command-placeholder mcp-confirm-body mcp-confirm-run mcp-confirm-title mcp-connect mcp-cwd mcp-disconnect ' +
  'mcp-empty-connect mcp-empty-entry mcp-env mcp-field-default mcp-field-json-invalid mcp-field-missing ' +
  'mcp-field-required mcp-field-type mcp-filter-prompts mcp-filter-resources mcp-filter-tools mcp-get-prompt ' +
  'mcp-http_status mcp-input_required mcp-list_truncated mcp-log mcp-log-col-id mcp-log-col-method mcp-log-col-ms ' +
  'mcp-log-count mcp-log-error mcp-log-result mcp-message_too_large mcp-read-resource mcp-restart mcp-result ' +
  'mcp-result-error mcp-rpc_error mcp-server_exited mcp-spawn_failed mcp-status-closed mcp-status-connected ' +
  'mcp-status-connecting mcp-timeout mcp-transport mcp-transport-http mcp-transport-stdio mcp-url-placeholder ' +
  'mcp-version_unsupported'
).split(' ');

describe('AC-36.a keys', () => {
  it('ac36_a_every_contract_key_is_in_en_and_vi', () => {
    for (const lang of ['en', 'vi']) {
      for (const [file, table] of Object.entries(CONTRACT)) {
        const have = new Set(keys(mustRead(`locales/${lang}/${file}.ftl`)));
        for (const k of Object.keys(table)) expect(have.has(k), `${lang}/${file}.ftl lacks ${k}`).toBe(true);
      }
    }
  });

  it('ac36_a_contract_en_texts', () => {
    for (const table of Object.values(CONTRACT)) for (const [k, [args, en]] of Object.entries(table)) expect(tr('en', k, args), k).toBe(en);
  });

  it('ac36_a_vi_differs_from_en_except_the_mode_name', () => {
    for (const table of Object.values(CONTRACT)) {
      for (const [k, [args]] of Object.entries(table)) {
        if (SAME_IN_VI.has(k)) continue;
        expect(tr('vi', k, args), k).not.toBe(tr('en', k, args));
      }
    }
    expect(tr('vi', 'assistant-agent-toggle')).toBe('Agent');
    expect(tr('vi', 'assistant-agent-client')).toBe('Trợ lý Sendrook');
  });

  it('ac36_a_no_em_dash', () => {
    for (const lang of ['en', 'vi']) {
      for (const file of Object.keys(CONTRACT)) expect(mustRead(`locales/${lang}/${file}.ftl`).includes('—'), `${lang}/${file}.ftl has an em dash`).toBe(false);
    }
  });

  it('ac36_a_no_new_mcp_keys', () => {
    const now = new Set<string>();
    for (const [path, src] of Object.entries(localeSources())) {
      if (!/\/locales\/(en|vi)\//.test(path)) continue;
      for (const k of keys(src)) if (k.startsWith('mcp-')) now.add(k);
    }
    expect([...now].sort()).toEqual([...BASE_MCP_KEYS].sort());
  });
});

describe('AC-36.b parity', () => {
  it('ac36_b_en_and_vi_hold_the_same_keys', () => {
    for (const file of Object.keys(CONTRACT)) {
      const en = keys(mustRead(`locales/en/${file}.ftl`)).sort();
      const vi = keys(mustRead(`locales/vi/${file}.ftl`)).sort();
      expect(vi, `${file}.ftl`).toEqual(en);
    }
  });
});
