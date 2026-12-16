// i18n of the assistant strings. Every contract key is in en and vi with the en text the contract gives,
// and vi differs from en for every string with letters. Every AI error and warning code has its
// `errors.ftl` key. The touched `.ftl` files have no em dash and every select closer is indented. The new
// Svelte sources have no hard-coded text, and the edited ones do not spell out the new strings.
//
// | Clause  | Tests |
// | AC-28.a | ac28_a_* (`cargo test -p sendrook-i18n` and `vitest run src/lib/i18n` run in the gate) |
// | AC-28.b | ac28_b_* (GATE `ftl-no-em-dash` runs in the gate) |
// | AC-28.c | ac28_c_* (the app's own `no-hardcoded` guard runs in the gate) |

import { describe, expect, it } from 'vitest';
import { SOURCES } from '../design-css';
import { localeSources, tr } from '../harness';
import { mustRead } from '../m4r/helpers';

function keys(ftl: string): string[] {
  return ftl
    .split('\n')
    .map((l) => /^([a-zA-Z][\w-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => !!k);
}

/** Contract keys per file with args and the en text of the contract. */
const CONTRACT: Record<string, Record<string, [Record<string, string>, string]>> = {
  assistant: {
    'assistant-title': [{}, 'Assistant'],
    'assistant-provider-gateway': [{ host: 'ai-gateway.example.com' }, 'Gateway · ai-gateway.example.com'],
    'assistant-provider-anthropic': [{}, 'Claude · your key'],
    'assistant-provider-openai': [{}, 'OpenAI-compatible · your key'],
    'assistant-provider-ollama': [{}, 'Local model (Ollama)'],
    'assistant-provider-off': [{}, 'Off'],
    'assistant-question-label': [{}, 'Question'],
    'assistant-question-placeholder': [{}, 'Ask about this request or response…'],
    'assistant-include-body': [{}, 'Include response body'],
    'assistant-review': [{}, 'Review and Send'],
    'assistant-send': [{}, 'Send'],
    'assistant-cancel': [{}, 'Cancel'],
    'assistant-stop': [{}, 'Stop'],
    'assistant-preview-before': [{ provider: 'Claude' }, 'What will be sent to Claude'],
    'assistant-preview-after': [{ provider: 'Claude' }, 'What was sent to Claude'],
    'assistant-preview-caption': [{}, 'Secrets and auth were masked. Nothing is sent until you press Send.'],
    'assistant-preview-show-json': [{}, 'Show request JSON'],
    'assistant-preview-endpoint': [{}, 'Endpoint'],
    'assistant-preview-model': [{}, 'Model'],
    'assistant-preview-headers': [{}, 'Headers'],
    'assistant-preview-details': [{}, 'Request details'],
    'assistant-add-request': [{}, 'Add to Request'],
    'assistant-copy': [{}, 'Copy'],
    'assistant-open-draft': [{}, 'Open as Draft'],
    'assistant-add-tests': [{}, 'Add to Tests'],
    'assistant-off-title': [{}, 'The assistant is off'],
    'assistant-off-body': [{}, 'No Sendrook server; your data goes straight to the provider, and only when you press Send.'],
    'assistant-no-key-title': [{ provider: 'Claude' }, 'No API key for Claude'],
    'assistant-setup': [{}, 'Set Up in Settings…'],
    'assistant-explain-question': [{}, 'Explain this error'],
    'assistant-check-pass': [{}, 'Pass'],
    'assistant-check-fail': [{}, 'Fail'],
    'assistant-col-target': [{}, 'Target'],
    'assistant-col-op': [{}, 'Check'],
    'assistant-col-expected': [{}, 'Expected'],
    'assistant-name-gateway': [{}, 'gateway'],
    'assistant-name-anthropic': [{}, 'Claude'],
    'assistant-name-openai': [{}, 'OpenAI'],
    'assistant-name-ollama': [{}, 'Ollama'],
  },
  settings: {
    'settings-section-assistant': [{}, 'Assistant'],
    'settings-assistant-privacy': [{}, 'There is no Sendrook server. Your data goes straight to the provider, and only when you press Send.'],
    'settings-assistant-provider': [{}, 'Provider'],
    'settings-assistant-kind-gateway': [{}, 'Gateway'],
    'settings-assistant-kind-anthropic': [{}, 'Anthropic'],
    'settings-assistant-kind-openai': [{}, 'OpenAI-compatible'],
    'settings-assistant-kind-ollama': [{}, 'Ollama'],
    'settings-assistant-kind-off': [{}, 'Off'],
    'settings-assistant-scheme': [{}, 'Auth scheme'],
    'settings-assistant-scheme-bearer': [{}, 'Bearer token'],
    'settings-assistant-scheme-x-api-key': [{}, 'x-api-key header'],
    'settings-assistant-headers': [{}, 'Custom headers'],
    'settings-assistant-headers-hint': [{}, 'Routing or tenant headers only. Put credentials in the API key field.'],
    'settings-assistant-header-name': [{}, 'Name'],
    'settings-assistant-header-value': [{}, 'Value'],
    'settings-assistant-header-add': [{}, 'Add Header'],
    'settings-assistant-header-remove': [{}, 'Remove Header'],
    'settings-assistant-models': [{}, 'Models'],
    'settings-assistant-models-hint': [{}, 'The first model is the default.'],
    'settings-assistant-models-default': [{}, 'Default'],
    'settings-assistant-models-add': [{}, 'Add Model'],
    'settings-assistant-models-remove': [{}, 'Remove Model'],
    'settings-assistant-models-up': [{}, 'Move Up'],
    'settings-assistant-model-placeholder': [{}, 'Model name'],
    'settings-assistant-models-refresh': [{}, 'Fetch from Provider'],
    'settings-assistant-test': [{}, 'Test Connection'],
    'settings-assistant-test-ok': [{ model: 'm-1' }, 'Connected (m-1)'],
    'settings-assistant-idle': [{}, 'Stream idle timeout'],
    'settings-assistant-idle-unit': [{}, 'seconds'],
    'settings-assistant-key': [{}, 'API key'],
    'settings-assistant-key-saved': [{}, 'Saved'],
    'settings-assistant-key-remove': [{}, 'Remove'],
    'settings-assistant-key-needs-workspace': [{}, 'Open a workspace to save the key'],
    'settings-assistant-base-url': [{}, 'Base URL'],
    'settings-assistant-base-url-hint': [{}, 'Leave empty for the official API, or enter your gateway URL'],
  },
  palette: {
    'palette-cmd-toggle-assistant': [{}, 'Toggle Assistant'],
  },
  menu: {
    'menu-view-assistant': [{}, 'Assistant'],
  },
  viewer: {
    'viewer-explain': [{}, 'Explain'],
  },
};

const ARGS = {
  provider: 'gateway', name: 'Authorization', secs: '0', url: 'http://api.example.test', model: 'm-9', retry_after: '30', status: '502',
  message: 'bad gateway', endpoint: 'https://api.anthropic.com/v1/messages', cause: 'connection refused', phase: 'idle', kind: 'assertions', reason: 'json',
};

/** Codes of › Mã with the en sentence of the contract, for `ARGS`. */
const CODES: Record<string, string> = {
  'ai.disabled': 'The assistant is off. Choose a provider in Settings.',
  'ai.key_missing': 'No API key is saved for gateway.',
  'ai.model_missing': 'Enter a model name for gateway in Settings.',
  'ai.question_empty': 'Type a question first.',
  'ai.endpoint_missing': 'Enter a base URL for gateway in Settings.',
  'ai.header_invalid': 'The header Authorization cannot be a custom header; credentials go in the API key field.',
  'ai.timeout_invalid': 'The idle timeout must be between 1 and 3600 seconds, not 0.',
  'ai.endpoint_invalid': 'The base URL http://api.example.test is not valid.',
  'ai.endpoint_insecure': 'An API key is only sent over HTTPS; http://api.example.test uses plain HTTP.',
  'ai.key_invalid': 'The provider rejected the API key.',
  'ai.model_not_found': 'The provider has no model named m-9.',
  'ai.rate_limited': 'The provider is rate limiting requests. Try again in 30 s.',
  'ai.provider_error': 'The provider answered 502: bad gateway',
  'ai.unreachable': 'Could not reach https://api.anthropic.com/v1/messages (connection refused).',
  'ai.timeout': 'The provider did not answer in time (idle, 0 s).',
  'ai.preview_expired': 'This preview is out of date. Review it again.',
  'ai.busy': 'The assistant is already answering in this window.',
  'ai.invalid_output': 'The suggested assertions could not be used (json).',
  'ai.reply_truncated': 'The reply was cut at the size limit.',
  'ai.models_unavailable': 'Could not list models from gateway (connection refused). You can still type model names.',
};

const codeKey = (code: string) => code.replace('.', '-');
const hasLetters = (s: string) => /\p{L}/u.test(s);

describe('AC-28.a keys', () => {
  it('ac28_a_every_contract_key_is_in_its_file_in_en_and_vi', () => {
    for (const lang of ['en', 'vi']) {
      for (const [file, table] of Object.entries(CONTRACT)) {
        const have = new Set(keys(mustRead(`locales/${lang}/${file}.ftl`)));
        for (const k of Object.keys(table)) expect(have.has(k), `${lang}/${file}.ftl lacks ${k}`).toBe(true);
      }
    }
  });

  it('ac28_a_contract_en_texts', () => {
    for (const table of Object.values(CONTRACT)) for (const [k, [args, en]] of Object.entries(table)) expect(tr('en', k, args), k).toBe(en);
  });

  it('ac28_a_vi_differs_from_en_for_every_new_string', () => {
    for (const table of Object.values(CONTRACT)) {
      for (const [k, [args]] of Object.entries(table)) {
        const en = tr('en', k, args);
        if (hasLetters(en)) expect(tr('vi', k, args), k).not.toBe(en);
      }
    }
  });

  it('ac28_a_en_and_vi_assistant_ftl_have_the_same_keys', () => {
    const en = keys(mustRead('locales/en/assistant.ftl')).sort();
    expect(keys(mustRead('locales/vi/assistant.ftl')).sort()).toEqual(en);
  });

  it('ac28_a_every_ai_code_has_its_errors_ftl_key_en_text_and_vi_translation', () => {
    for (const lang of ['en', 'vi']) {
      const have = new Set(keys(mustRead(`locales/${lang}/errors.ftl`)));
      for (const code of Object.keys(CODES)) expect(have.has(codeKey(code)), `${lang}/errors.ftl lacks ${codeKey(code)}`).toBe(true);
    }
    for (const [code, en] of Object.entries(CODES)) {
      expect(tr('en', codeKey(code), ARGS), code).toBe(en);
      expect(tr('vi', codeKey(code), ARGS), code).not.toBe(en);
    }
  });

  it('ac28_a_rate_limited_without_retry_after', () => {
    const args = { ...ARGS, retry_after: 0 };
    expect(tr('en', 'ai-rate_limited', args)).toBe('The provider is rate limiting requests. Try again later.');
    expect(tr('vi', 'ai-rate_limited', args)).not.toBe(tr('en', 'ai-rate_limited', args));
  });
});

describe('AC-28.b Fluent files', () => {
  const FILES = ['assistant', 'settings', 'errors', 'palette', 'menu', 'viewer'];

  it('ac28_b_no_em_dash_in_the_touched_files', () => {
    for (const lang of ['en', 'vi']) {
      for (const file of FILES) expect(mustRead(`locales/${lang}/${file}.ftl`).includes('—'), `${lang}/${file}.ftl has an em dash`).toBe(false);
    }
    for (const [path, text] of Object.entries(localeSources())) {
      if (/\/locales\/(en|vi)\/assistant\.ftl$/.test(path)) expect(text.includes('—'), path).toBe(false);
    }
  });

  it('ac28_b_select_closers_are_indented', () => {
    for (const lang of ['en', 'vi']) {
      for (const file of FILES) {
        const lines = mustRead(`locales/${lang}/${file}.ftl`).split('\n');
        const bad = lines.map((l, i) => [l, i + 1] as const).filter(([l]) => /^\}/.test(l));
        expect(bad.map(([, n]) => n), `${lang}/${file}.ftl closers at column 0`).toEqual([]);
      }
    }
  });

  it('ac28_b_rate_limited_selects_on_retry_after', () => {
    for (const lang of ['en', 'vi']) {
      const lines = mustRead(`locales/${lang}/errors.ftl`).split('\n');
      const at = lines.findIndex((l) => /^ai-rate_limited\s*=/.test(l));
      expect(at, `${lang}/errors.ftl has ai-rate_limited`).toBeGreaterThanOrEqual(0);
      expect(lines.slice(at, at + 6).join('\n')).toMatch(/\{\s*\$retry_after\s*->/);
    }
  });
});

// ---------------------------------------------------------------- hard-coded text

/** Drops `{…}` expressions and blocks, keeping what is outside them. */
function outsideBraces(s: string): string {
  let out = '';
  let depth = 0;
  for (const ch of s) {
    if (ch === '{') depth++;
    else if (ch === '}') depth = Math.max(0, depth - 1);
    else if (depth === 0) out += ch;
  }
  return out;
}

/** Literal user-facing text in a Svelte template: text nodes and text attributes with letters. */
function hardcoded(src: string): string[] {
  const markup = outsideBraces(
    src
      .replace(/<script[\s\S]*?<\/script>/g, '')
      .replace(/<style[\s\S]*?<\/style>/g, '')
      .replace(/<!--[\s\S]*?-->/g, ''),
  );
  const attrs = [...markup.matchAll(/\s(title|aria-label|placeholder|alt|label)="([^"]*)"/g)].filter((m) => /\p{L}/u.test(m[2])).map((m) => `${m[1]}="${m[2]}"`);
  const nodes = markup
    .replace(/<[^>]*>/g, '\n')
    .split('\n')
    .map((s) => s.trim())
    .filter((s) => /\p{L}/u.test(s));
  return [...attrs, ...nodes];
}

const NEW_SOURCES = [
  'lib/ui/FloatPanel.svelte',
  'lib/ui/Disclosure.svelte',
  'lib/components/assistant/AssistantPanel.svelte',
  'lib/components/assistant/ArtifactCard.svelte',
  'lib/components/settings/AssistantSettings.svelte',
];

describe('AC-28.c no hard-coded text', () => {
  it('ac28_c_new_assistant_sources_have_no_hard_coded_text_and_no_em_dash', () => {
    for (const p of NEW_SOURCES) {
      const src = SOURCES[p];
      expect(src, `app/ui/src/${p}`).toBeDefined();
      expect(src.includes('—'), `${p} has an em dash`).toBe(false);
      expect(hardcoded(src), `${p} hard-coded text`).toEqual([]);
    }
  });

  it('ac28_c_edited_sources_do_not_spell_out_the_new_strings', () => {
    const literals = [
      'Review and Send',
      'What will be sent to',
      'What was sent to',
      'Secrets and auth were masked',
      'Include response body',
      'Explain this error',
      'Open as Draft',
      'Add to Tests',
      'Add to Request',
      'Test Connection',
      'Fetch from Provider',
      'Toggle Assistant',
      'Claude · your key',
      'Open a workspace to save the key',
    ];
    const edited = Object.entries(SOURCES).filter(
      ([p]) =>
        p.endsWith('.svelte') &&
        (p.startsWith('lib/components/assistant/') ||
          p.startsWith('lib/components/settings/') ||
          p === 'lib/components/viewer/ResponseViewer.svelte' ||
          p === 'lib/ui/FloatPanel.svelte' ||
          p === 'lib/ui/Disclosure.svelte' ||
          p === 'App.svelte' ||
          p === 'SettingsWindow.svelte'),
    );
    expect(edited.length).toBeGreaterThan(0);
    for (const [path, src] of edited) {
      const markup = src.replace(/<!--[\s\S]*?-->/g, '').replace(/\/\/.*$/gm, '').replace(/\/\*[\s\S]*?\*\//g, '');
      for (const l of literals) expect(markup.includes(l), `${path} spells out "${l}"`).toBe(false);
    }
  });
});
