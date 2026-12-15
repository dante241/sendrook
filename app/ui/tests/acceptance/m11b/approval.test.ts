// Permission review of a plugin in the Extensions window. A new plugin's card stands out and lists each
// permission it declares, ticked by default except reading secrets: network with its host globs, variables
// with its prefix, secrets with the manifest's reason. "Approve and Enable" sends the ticks, "Don’t Enable"
// disables the plugin, and turning the Switch on while it is new moves focus to Approve without a call. An
// enabled plugin's card has no buttons and each tick change is saved at once. Undeclared permissions have
// no row.
//
// | Clause  | Tests |
// | AC-32.a | ac32_a_* |
// | AC-32.b | ac32_b_* |
// | AC-32.c | ac32_c_* |
// | AC-32.d | ac32_d_* |
// | AC-32.e | ac32_e_* |
// | AC-32.f | ac32_f_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  COGNITO,
  COGNITO_HOSTS,
  COGNITO_ITEM,
  COGNITO_MANIFEST,
  COGNITO_SECRETS_REASON,
  FAKER_ITEM,
  FAKER_MANIFEST,
  callsOf,
  checkboxOf,
  closeWindow,
  faker,
  find,
  isChecked,
  manifest,
  one,
  openPlugins,
  permissions,
  pluginCatalog,
  pluginInfo,
  pluginWrites,
  resetPlugins,
  selected,
  settle,
  switchOf,
  text,
  thunder,
  toggleCheck,
  tr,
} from './helpers';

beforeEach(() => resetPlugins());
afterEach(closeWindow);

async function cognitoCard(): Promise<HTMLElement> {
  await openPlugins({ item: COGNITO_ITEM });
  await selected(COGNITO_ITEM);
  return permissions();
}

describe('AC-32.a new plugin', () => {
  it('ac32_a_card_has_attention_and_heading', async () => {
    const card = await cognitoCard();
    expect(card.getAttribute('data-attention')).toBe('true');
    expect(text(card)).toContain(tr('en', 'extensions-plugin-asks'));
    expect(tr('en', 'extensions-plugin-asks')).toBe('This plugin asks for');
  });

  it('ac32_a_network_row_checked_with_hosts', async () => {
    const card = await cognitoCard();
    const row = await find('ext-plugin-perm-network', card);
    expect(isChecked(checkboxOf(row))).toBe(true);
    expect(text(row)).toContain(tr('en', 'extensions-plugin-network'));
    expect(text(row)).toContain(COGNITO_HOSTS.join(', '));
    expect(text(row)).toContain('*.amazoncognito.com, cognito-idp.*.amazonaws.com');
  });

  it('ac32_a_variables_row_checked_with_prefix', async () => {
    const card = await cognitoCard();
    const row = await find('ext-plugin-perm-variables', card);
    expect(isChecked(checkboxOf(row))).toBe(true);
    expect(text(row)).toContain(tr('en', 'extensions-plugin-variables'));
    expect(text(row)).toContain('cognito.');
  });

  it('ac32_a_secrets_row_unchecked_with_manifest_reason', async () => {
    const card = await cognitoCard();
    const row = await find('ext-plugin-perm-secrets', card);
    expect(isChecked(checkboxOf(row))).toBe(false);
    expect(text(row)).toContain(tr('en', 'extensions-plugin-secrets'));
    expect(text(row)).toContain(COGNITO_SECRETS_REASON);
  });

  it('ac32_a_secrets_without_reason_uses_the_default_caption', async () => {
    const m = { ...COGNITO_MANIFEST, permissions: { ...COGNITO_MANIFEST.permissions, secrets: {} } };
    resetPlugins({ catalog: pluginCatalog([pluginInfo(m, 'new', { file: 'cognito-auth.wasm' })]) });
    const card = await cognitoCard();
    expect(text(await find('ext-plugin-perm-secrets', card))).toContain(tr('en', 'extensions-plugin-secrets-caption'));
  });
});

describe('AC-32.b Approve and Enable', () => {
  it('ac32_b_approve_sends_the_default_ticks', async () => {
    await cognitoCard();
    const approve = await find('ext-plugin-approve');
    expect(text(approve)).toBe(tr('en', 'extensions-plugin-approve'));
    await fireEvent.click(approve);
    await waitFor(() => expect(callsOf('plugin_approve')).toEqual([{ id: COGNITO, grants: { network: true, variables: true, secrets: false } }]));
  });

  it('ac32_b_unticked_network_is_sent_false', async () => {
    const card = await cognitoCard();
    await toggleCheck(await find('ext-plugin-perm-network', card));
    expect(pluginWrites(), 'a tick change of a new plugin calls nothing').toEqual({});
    await fireEvent.click(await find('ext-plugin-approve'));
    await waitFor(() => expect(callsOf('plugin_approve')).toEqual([{ id: COGNITO, grants: { network: false, variables: true, secrets: false } }]));
  });
});

describe('AC-32.c Don’t Enable', () => {
  it('ac32_c_decline_disables_the_plugin', async () => {
    await cognitoCard();
    const decline = await find('ext-plugin-decline');
    expect(text(decline)).toBe(tr('en', 'extensions-plugin-decline'));
    await fireEvent.click(decline);
    await waitFor(() => expect(callsOf('plugin_set_enabled')).toEqual([{ id: COGNITO, enabled: false }]));
    expect(callsOf('plugin_approve')).toEqual([]);
  });
});

describe('AC-32.d Switch of a new plugin', () => {
  it('ac32_d_switch_on_focuses_approve_and_calls_nothing', async () => {
    await cognitoCard();
    const sw = switchOf(await find('ext-plugin-switch'));
    await fireEvent.click(sw);
    await settle(80);
    expect(pluginWrites()).toEqual({});
    const approve = await find('ext-plugin-approve');
    await waitFor(() => expect(document.activeElement === approve || approve.contains(document.activeElement), 'focus on ext-plugin-approve').toBe(true));
    expect(switchOf(one('ext-plugin-switch')!).getAttribute('aria-checked')).toBe('false');
  });
});

describe('AC-32.e enabled plugin', () => {
  const NET_FAKER = { ...FAKER_MANIFEST, permissions: { network: { hosts: ['api.faker.test'] } } };

  function enabledFaker(): void {
    resetPlugins({ catalog: pluginCatalog([pluginInfo(NET_FAKER, 'enabled', { grants: { network: true, variables: false, secrets: false } }), thunder()]) });
  }

  it('ac32_e_card_has_no_attention_and_no_buttons', async () => {
    enabledFaker();
    await openPlugins({ item: FAKER_ITEM });
    await selected(FAKER_ITEM);
    const card = await permissions();
    expect(card.getAttribute('data-attention') === 'true', 'no data-attention').toBe(false);
    expect(isChecked(checkboxOf(await find('ext-plugin-perm-network', card)))).toBe(true);
    expect(one('ext-plugin-approve')).toBeNull();
    expect(one('ext-plugin-decline')).toBeNull();
  });

  it('ac32_e_tick_change_calls_plugin_set_grants', async () => {
    enabledFaker();
    await openPlugins({ item: FAKER_ITEM });
    await selected(FAKER_ITEM);
    await toggleCheck(await find('ext-plugin-perm-network', await permissions()));
    await waitFor(() => expect(callsOf('plugin_set_grants')).toEqual([{ id: 'faker', grants: { network: false, variables: false, secrets: false } }]));
    expect(callsOf('plugin_approve')).toEqual([]);
  });
});

describe('AC-32.f undeclared permissions', () => {
  it('ac32_f_no_secrets_declared_no_secrets_row', async () => {
    const m = { ...COGNITO_MANIFEST, permissions: { network: COGNITO_MANIFEST.permissions.network, variables: COGNITO_MANIFEST.permissions.variables } };
    resetPlugins({ catalog: pluginCatalog([pluginInfo(m, 'new', { file: 'cognito-auth.wasm' }), faker()]) });
    const card = await cognitoCard();
    await find('ext-plugin-perm-network', card);
    await find('ext-plugin-perm-variables', card);
    expect(one('ext-plugin-perm-secrets')).toBeNull();
  });

  it('ac32_f_no_permissions_heading_caption_and_buttons_only', async () => {
    const m = manifest(COGNITO, 'Cognito Auth', '1.2.0', { provides: COGNITO_MANIFEST.provides });
    resetPlugins({ catalog: pluginCatalog([pluginInfo(m, 'new'), faker()]) });
    const card = await cognitoCard();
    expect(text(card)).toContain(tr('en', 'extensions-plugin-asks'));
    expect(text(card)).toContain(tr('en', 'extensions-plugin-asks-caption'));
    for (const id of ['ext-plugin-perm-network', 'ext-plugin-perm-variables', 'ext-plugin-perm-secrets']) expect(one(id), id).toBeNull();
    await find('ext-plugin-approve');
    await find('ext-plugin-decline');
  });
});
