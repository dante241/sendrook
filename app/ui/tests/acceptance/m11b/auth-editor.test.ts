// Plugin auth in the main window. The Type menu of the auth editor lists the 10 built-in types, then a
// separator and one "<label> (Plugin)" entry per auth type of an enabled plugin. Picking one writes a
// plugin auth with empty fields and shows the manifest's fields (secret ones masked); typing goes through
// the usual auth edit. `plugins://changed` drops entries of a plugin turned off. A request whose plugin is
// not installed keeps its raw fields editable, names the plugin "(not installed)", and shows a banner that
// opens Extensions on the plugins. Template suggestions offer plugin functions, and the Import sheet labels
// a plugin source by its importer.
//
// | Clause  | Tests |
// | AC-34.a | ac34_a_* |
// | AC-34.b | ac34_b_* |
// | AC-34.c | ac34_c_* |
// | AC-34.d | ac34_d_* |
// | AC-34.e | ac34_e_* |
// | AC-34.f | ac34_f_* |
// | AC-34.g | ac34_g_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { filterSuggestions, templateSuggestions } from '../../../src/lib/template-complete';
import { ID, byTestId, calls, defaultRequests, derivedVarsContext, emitEvent, envSnapshot, one, openRequest, request, requestTab, type Json } from '../harness';
import { find, settle } from '../m2/helpers';
import { setValue } from '../m3/helpers';
import { bootM3b } from '../m3b/helpers';
import { batch, bootImport, item, openImport, rowByKey, source } from '../m4c/helpers';
import { COGNITO, EMPTY_CATALOG, authTypesCatalog, callsOf, cognito, faker, nameOf, pluginCatalog, text, thunder, tr } from './helpers';

const BUILT_IN = ['inherit', 'none', 'basic', 'bearer', 'api_key', 'digest', 'oauth2', 'oauth1', 'aws_sigv4', 'jwt'];
const COGNITO_VALUE = 'plugin:cognito-auth:cognito';
const MISSING_AUTH = { type: 'plugin', plugin: COGNITO, auth_type: 'cognito', fields: { client_id: 'abc' } };

function withAuth(auth: Json): Record<string, Json> {
  return { ...defaultRequests(), [ID.list]: request(ID.list, 'List users', 'GET', 'https://api.x/users', { auth }) };
}

/** Boots with `catalog` served by `plugin_list`, opens `ID.list` pinned and shows its auth editor. */
async function authTab(auth: Json = { type: 'inherit' }, catalog: Json = authTypesCatalog()): Promise<HTMLElement> {
  await bootM3b({ requests: withAuth(auth), extra: { plugin_list: () => catalog, window_open_extensions: () => null } });
  await waitFor(() => expect(callsOf('plugin_list').length, 'the main window asks for plugin_list').toBeGreaterThan(0));
  await openRequest(ID.list, true);
  await requestTab('auth' as never);
  return find('auth-editor');
}

function typeSelect(root: ParentNode = document): HTMLSelectElement {
  const el = one('auth-type', root as Element);
  const s = el instanceof HTMLSelectElement ? el : el?.querySelector('select');
  if (!s) throw new Error('no auth-type select');
  return s;
}

const options = (s: HTMLSelectElement): HTMLOptionElement[] => Array.from(s.options);

async function pick(s: HTMLSelectElement, value: string): Promise<void> {
  if (!options(s).some((o) => o.value === value)) throw new Error(`auth-type has no ${value} in ${JSON.stringify(options(s).map((o) => o.value))}`);
  s.value = value;
  await fireEvent.change(s, { target: { value } });
}

function authEdits(): Json[] {
  return (calls('request_edit' as never) as Json[]).filter((c) => c.edit && 'Auth' in c.edit).map((c) => c.edit.Auth);
}

/** The input or textarea named `label` inside `root`. */
function labelled(root: HTMLElement, label: string): HTMLInputElement {
  const c = Array.from(root.querySelectorAll<HTMLInputElement>('input, textarea')).find((i) => nameOf(i) === label);
  if (!c) {
    const names = Array.from(root.querySelectorAll<HTMLInputElement>('input, textarea')).map((i) => nameOf(i));
    throw new Error(`no field named ${label} in ${JSON.stringify(names)}`);
  }
  return c;
}

describe('AC-34.a Type menu', () => {
  it('ac34_a_plugin_type_after_the_built_ins_and_a_separator', async () => {
    const editor = await authTab();
    const s = typeSelect(editor);
    await waitFor(() => expect(options(s).map((o) => o.value)).toEqual([...BUILT_IN, 'plugin:-', COGNITO_VALUE]));
    const sep = options(s)[BUILT_IN.length];
    expect(sep.disabled).toBe(true);
    expect(sep.textContent).toBe('──────');
    const opt = options(s)[BUILT_IN.length + 1];
    expect(text(opt)).toBe(tr('en', 'auth-type-plugin', { label: 'Amazon Cognito' }));
    expect(text(opt)).toBe('Amazon Cognito (Plugin)');
  });

  it('ac34_a_no_enabled_plugin_no_separator', async () => {
    const editor = await authTab({ type: 'inherit' }, pluginCatalog([cognito('new'), faker(), thunder()]));
    await settle(50);
    expect(options(typeSelect(editor)).map((o) => o.value)).toEqual(BUILT_IN);
  });
});

describe('AC-34.b picking a plugin type', () => {
  it('ac34_b_pick_writes_plugin_auth_with_empty_fields', async () => {
    const editor = await authTab({ type: 'none' });
    await waitFor(() => expect(options(typeSelect(editor)).some((o) => o.value === COGNITO_VALUE)).toBe(true));
    await pick(typeSelect(editor), COGNITO_VALUE);
    await waitFor(() => expect(authEdits().at(-1)).toEqual({ type: 'plugin', plugin: COGNITO, auth_type: 'cognito', fields: {} }));
  });

  it('ac34_b_manifest_fields_with_masked_secret', async () => {
    const editor = await authTab({ type: 'plugin', plugin: COGNITO, auth_type: 'cognito', fields: {} });
    await waitFor(() => expect(typeSelect(editor).value).toBe(COGNITO_VALUE));
    await waitFor(() => labelled(editor, 'Client ID'));
    expect(labelled(editor, 'Client ID').type).not.toBe('password');
    expect(labelled(editor, 'Client secret').type).toBe('password');
    expect(labelled(editor, 'User pool')).toBeDefined();
  });
});

describe('AC-34.c editing fields', () => {
  it('ac34_c_typing_updates_fields_through_request_edit', async () => {
    const editor = await authTab({ type: 'plugin', plugin: COGNITO, auth_type: 'cognito', fields: {} });
    const input = await waitFor(() => labelled(editor, 'Client ID'));
    await setValue(input, 'my-client');
    await waitFor(() => expect(authEdits().at(-1)).toMatchObject({ type: 'plugin', plugin: COGNITO, auth_type: 'cognito', fields: { client_id: 'my-client' } }));
  });
});

describe('AC-34.d catalog changes', () => {
  it('ac34_d_plugin_turned_off_drops_its_entry', async () => {
    const editor = await authTab();
    await waitFor(() => expect(options(typeSelect(editor)).some((o) => o.value === COGNITO_VALUE)).toBe(true));
    await emitEvent('plugins://changed', pluginCatalog([cognito('disabled'), faker(), thunder()]));
    await waitFor(() => expect(options(typeSelect(editor)).map((o) => o.value)).toEqual(BUILT_IN));
  });
});

describe('AC-34.e plugin not installed', () => {
  it('ac34_e_select_names_the_missing_plugin', async () => {
    const editor = await authTab(MISSING_AUTH, EMPTY_CATALOG);
    const missing = await find('auth-plugin-missing');
    const want = tr('en', 'auth-type-plugin-missing', { plugin: COGNITO, auth_type: 'cognito' });
    expect(want).toBe('cognito-auth · cognito (not installed)');
    expect(text(missing)).toBe(want);
    const chosen = typeSelect(editor).selectedOptions[0];
    expect(text(chosen)).toBe(want);
    expect(chosen.disabled).toBe(true);
  });

  it('ac34_e_raw_field_is_editable', async () => {
    await authTab(MISSING_AUTH, EMPTY_CATALOG);
    const raw = await waitFor(() => {
      const inputs = byTestId('auth-plugin-raw-field').flatMap((f) => (f.matches('input, textarea') ? [f as HTMLInputElement] : Array.from(f.querySelectorAll<HTMLInputElement>('input, textarea'))));
      const c = inputs.find((i) => i.value === 'abc');
      if (!c) throw new Error('no auth-plugin-raw-field with abc');
      return c;
    });
    expect(raw.disabled || raw.readOnly).toBe(false);
    await setValue(raw, 'xyz');
    await waitFor(() => expect(authEdits().at(-1)).toMatchObject({ type: 'plugin', plugin: COGNITO, auth_type: 'cognito', fields: { client_id: 'xyz' } }));
  });

  it('ac34_e_banner_opens_extensions_on_plugins', async () => {
    await authTab(MISSING_AUTH, EMPTY_CATALOG);
    const banner = await find('auth-plugin-banner');
    expect(text(banner)).toContain(tr('en', 'auth-plugin-banner', { state: 'missing', plugin: COGNITO }));
    expect(text(banner)).toContain('is not installed');
    await fireEvent.click(await find('auth-plugin-banner-open'));
    await waitFor(() => expect(callsOf('window_open_extensions')).toEqual([{ item: 'plugins' }]));
  });

  it('ac34_e_new_or_disabled_plugin_banner_says_not_enabled', async () => {
    for (const status of ['new', 'disabled'] as const) {
      await authTab({ ...MISSING_AUTH }, pluginCatalog([cognito(status), faker(), thunder()]));
      const banner = await find('auth-plugin-banner');
      expect(text(banner), status).toContain(tr('en', 'auth-plugin-banner', { state: 'disabled', plugin: COGNITO }));
      expect(text(banner), status).toContain('is not enabled');
    }
  });
});

describe('AC-34.f template suggestions', () => {
  const functionsCtx = (): Json => ({ ...derivedVarsContext(ID.list, envSnapshot({ revision: 3 }), defaultRequests()), functions: ['faker.email', 'faker.name'] });

  it('ac34_f_suggestions_offer_plugin_functions', () => {
    const s = templateSuggestions('https://x/{{$f', '', functionsCtx());
    expect(s).not.toBeNull();
    const labels = filterSuggestions(s!.options, '$f').map((o) => o.label);
    expect(labels).toContain('$faker.name');
    expect(labels).toContain('$faker.email');
    const name = s!.options.find((o) => o.label === '$faker.name');
    expect(name?.apply).toBe('$faker.name}}');
  });

  it('ac34_f_url_input_lists_faker_name_after_typing', async () => {
    await bootM3b({ requests: withAuth({ type: 'inherit' }), world: { varsContexts: { [ID.list]: functionsCtx() } }, extra: { plugin_list: () => authTypesCatalog() } });
    await openRequest(ID.list, true);
    const input = (await find('url-input')) as HTMLInputElement;
    input.focus();
    input.value = 'https://api.x/users?a={{$f';
    input.setSelectionRange(input.value.length, input.value.length);
    await fireEvent.input(input);
    const list = await find('template-suggest');
    await waitFor(() => expect(byTestId('template-suggest-item', list).map((i) => i.textContent ?? '').some((t) => t.includes('$faker.name'))).toBe(true));
  });
});

describe('AC-34.g Import sheet', () => {
  it('ac34_g_plugin_source_is_labelled_by_its_importer', async () => {
    const PICKED = '/Users/ann/Downloads/thunder.json';
    await bootImport({
      'plugin:dialog|open': () => [PICKED],
      import_preview_paths: () =>
        batch([source(PICKED, 'thunder.json', 'plugin', [item('k-thunder', 'collection', 'Thunder', { requests: 1 })], { plugin: { id: 'thunder', label: 'Thunder Client' } })], { inputs: 1 }),
    });
    await openImport();
    await fireEvent.click(await find('import-pick'));
    await waitFor(() => expect(callsOf('import_preview_paths').length).toBe(1));
    const row = await waitFor(() => rowByKey('k-thunder'));
    const want = tr('en', 'import-format-plugin', { label: 'Thunder Client' });
    expect(want).toBe('Thunder Client (plugin)');
    expect(text(one('import-row-format', row))).toBe(want);
  });
});
