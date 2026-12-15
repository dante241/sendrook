// Plugin auth types in `AuthEditor`: the Type menu lists the enabled plugins' auth types after the
// built-in kinds, picking one writes a plugin auth, the manifest's fields are shown (secret ones masked),
// and a plugin auth whose plugin is unknown, off or lacks the type keeps its fields editable as written.
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { Auth, PluginCatalog } from '../../bindings';
import { setLang } from '../../i18n';
import { pluginCatalog } from '../../stores/plugins';
import AuthEditor from './AuthEditor.svelte';

const BUILT_IN = ['inherit', 'none', 'basic', 'bearer', 'api_key', 'digest', 'oauth2', 'oauth1', 'aws_sigv4', 'jwt'];
const COGNITO = 'plugin:cognito-auth:cognito';
const FIELDS = [
  { key: 'client_id', label: 'Client ID' },
  { key: 'client_secret', label: 'Client secret', secret: true },
];

function plugin(id: string, status: 'new' | 'enabled' | 'disabled') {
  return { installed: { id, status } };
}

function catalog(status: 'new' | 'enabled' | 'disabled' | null, authTypes = true): PluginCatalog {
  const enabled = status === 'enabled' && authTypes;
  return {
    plugins: status ? [plugin('cognito-auth', status)] : [],
    auth_types: enabled ? [{ plugin: 'cognito-auth', plugin_name: 'Cognito Auth', auth_type: 'cognito', label: 'Amazon Cognito', fields: FIELDS }] : [],
    functions: [],
    limits: { timeout_ms: 5000, memory_bytes: 67108864 },
    warnings: [],
  } as unknown as PluginCatalog;
}

const cognitoAuth = (fields: Record<string, string> = {}) => ({ type: 'plugin', plugin: 'cognito-auth', auth_type: 'cognito', fields }) as unknown as Auth;

const one = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const typeSelect = () => one('auth-type') as HTMLSelectElement;
const values = () => [...typeSelect().options].map((o) => o.value);

function editor(auth: Auth, opts: { container?: boolean } = {}) {
  const onchange = vi.fn();
  render(AuthEditor, { auth, onchange, ...opts });
  return onchange;
}

/** The input labelled `label` (its row label, through `aria-labelledby`). */
function input(label: string): HTMLInputElement {
  const found = [...document.querySelectorAll<HTMLInputElement>('input')].find((i) => {
    const by = i.getAttribute('aria-labelledby');
    return by && document.getElementById(by)?.textContent?.trim() === label;
  });
  if (!found) throw new Error(`no input labelled ${label}`);
  return found;
}

async function change(el: HTMLInputElement | HTMLSelectElement, value: string) {
  el.value = value;
  await fireEvent.change(el, { target: { value } });
}

beforeEach(() => {
  setLang('en');
  mockCommands({ window_open_extensions: () => null } as never);
});
afterEach(() => {
  cleanup();
  pluginCatalog.set(null);
});

describe('Type menu', () => {
  it('lists enabled plugin types after a separator, and nothing more without one', async () => {
    pluginCatalog.set(catalog('enabled'));
    editor({ type: 'none' } as Auth);
    expect(values()).toEqual([...BUILT_IN, 'plugin:-', COGNITO]);
    expect(typeSelect().options[BUILT_IN.length].disabled).toBe(true);
    expect(typeSelect().options[BUILT_IN.length + 1].textContent).toBe('Amazon Cognito (Plugin)');
    pluginCatalog.set(catalog('disabled'));
    await waitFor(() => expect(values()).toEqual(BUILT_IN));
  });

  it('offers plugin types on a collection too, without Inherit', () => {
    pluginCatalog.set(catalog('enabled'));
    editor({ type: 'none' } as Auth, { container: true });
    expect(values()).toEqual([...BUILT_IN.slice(1), 'plugin:-', COGNITO]);
  });

  it('picking a plugin type writes a plugin auth with no fields; picking back a built-in starts it', async () => {
    pluginCatalog.set(catalog('enabled'));
    const onchange = editor({ type: 'none' } as Auth);
    await change(typeSelect(), COGNITO);
    expect(onchange).toHaveBeenLastCalledWith({ type: 'plugin', plugin: 'cognito-auth', auth_type: 'cognito', fields: {} });
    await change(typeSelect(), 'bearer');
    expect(onchange).toHaveBeenLastCalledWith({ type: 'bearer', token: '' });
  });
});

describe('plugin fields', () => {
  it('shows the manifest fields, masks the secret one and writes typed values into fields', async () => {
    pluginCatalog.set(catalog('enabled'));
    const onchange = editor(cognitoAuth({ client_secret: 's' }));
    expect(typeSelect().value).toBe(COGNITO);
    expect(input('Client ID').type).toBe('text');
    expect(input('Client secret').type).toBe('password');
    await change(input('Client ID'), 'my-client');
    expect(onchange).toHaveBeenLastCalledWith({ type: 'plugin', plugin: 'cognito-auth', auth_type: 'cognito', fields: { client_secret: 's', client_id: 'my-client' } });
    expect(one('auth-plugin-banner')).toBeNull();
  });
});

describe('plugin not usable', () => {
  it('not installed: names it in the menu, keeps raw fields editable, banner opens Extensions', async () => {
    pluginCatalog.set(catalog(null));
    const onchange = editor(cognitoAuth({ client_id: 'abc' }));
    const chosen = typeSelect().selectedOptions[0];
    expect(chosen.textContent).toBe('cognito-auth · cognito (not installed)');
    expect(chosen.disabled).toBe(true);
    const raw = one('auth-plugin-raw-field') as HTMLInputElement;
    expect(raw.value).toBe('abc');
    expect(raw.type).toBe('password');
    await change(raw, 'xyz');
    expect(onchange).toHaveBeenLastCalledWith({ type: 'plugin', plugin: 'cognito-auth', auth_type: 'cognito', fields: { client_id: 'xyz' } });
    expect(one('auth-plugin-banner')?.textContent).toContain('Plugin cognito-auth is not installed.');
    await fireEvent.click(one('auth-plugin-banner-open')!);
    await waitFor(() => expect(calls('window_open_extensions' as never)).toEqual([{ item: 'plugins' }]));
  });

  it('installed but new or off: the banner says not enabled', () => {
    for (const status of ['new', 'disabled'] as const) {
      pluginCatalog.set(catalog(status));
      editor(cognitoAuth());
      expect(one('auth-plugin-banner')?.textContent, status).toContain('Plugin cognito-auth is not enabled.');
      cleanup();
    }
  });

  it('enabled without that auth type, or catalog not read yet: missing entry, no banner', () => {
    for (const c of [catalog('enabled', false), null]) {
      pluginCatalog.set(c);
      editor(cognitoAuth({ client_id: 'abc' }));
      expect(one('auth-plugin-missing')).not.toBeNull();
      expect(one('auth-plugin-banner')).toBeNull();
      cleanup();
    }
  });
});
