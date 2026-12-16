import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { AiSettings_Serialize, UserSettings_Serialize } from '../../bindings';
import { setLang, tCode } from '../../i18n';
import { calls, mockCommands } from '../../../test/ipc-mock';
import AssistantSettings from './AssistantSettings.svelte';

const GATEWAY = 'https://ai-gateway.example.com';

function withAi(ai: AiSettings_Serialize): UserSettings_Serialize {
  return { ai } as UserSettings_Serialize;
}

/** Renders the section over `ai`; returns every `ai` it asked to save. */
function mount(ai: AiSettings_Serialize, keyState: () => unknown = () => true) {
  mockCommands({ ai_key_state: keyState, secret_set: () => null });
  const saved: AiSettings_Serialize[] = [];
  render(AssistantSettings, { props: { settings: withAi(ai), onchange: (next: AiSettings_Serialize) => saved.push(next) } });
  return saved;
}

const byId = (id: string, root: ParentNode = document) => root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const allById = (id: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`)];

async function type(el: HTMLElement, value: string) {
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
}

beforeEach(() => setLang('en'));
afterEach(cleanup);

describe('custom header names', () => {
  it.for(['x-api-key', 'COOKIE', 'Content-Type', 'Anthropic-Version', 'X Tenant'])('refuses %s in place and never saves it', async (name) => {
    const saved = mount({ provider: 'gateway', gateway: { base_url: GATEWAY, auth_scheme: 'bearer' } });
    await fireEvent.click(byId('settings-assistant-header-add')!);
    const row = allById('settings-assistant-header').at(-1)!;
    await type(byId('settings-assistant-header-name', row)!, name);
    await type(byId('settings-assistant-header-value', row)!, 'v');
    expect(byId('settings-assistant-header-error', row)?.textContent?.trim()).toBe(tCode('ai.header_invalid', { name }));
    expect(saved).toEqual([]);
  });

  it('saves a routing header once its name is valid', async () => {
    const saved = mount({ provider: 'gateway', gateway: { base_url: GATEWAY, auth_scheme: 'bearer' } });
    await fireEvent.click(byId('settings-assistant-header-add')!);
    const row = allById('settings-assistant-header').at(-1)!;
    await type(byId('settings-assistant-header-value', row)!, 'eu');
    expect(saved).toEqual([]);
    await type(byId('settings-assistant-header-name', row)!, 'X-Route');
    expect(saved.at(-1)?.gateway?.custom_headers).toEqual({ 'X-Route': 'eu' });
  });
});

describe('kind settings', () => {
  it('turning the assistant off drops only the provider', async () => {
    const saved = mount({ provider: 'gateway', gateway: { base_url: GATEWAY, auth_scheme: 'bearer', models: ['m-1'] } });
    const select = byId('settings-assistant-provider') as HTMLSelectElement;
    await fireEvent.change(select, { target: { value: 'off' } });
    expect(saved.at(-1)).toEqual({ gateway: { base_url: GATEWAY, auth_scheme: 'bearer', models: ['m-1'] } });
  });

  it('an emptied optional base URL goes back to the kind default instead of saving an empty URL', async () => {
    const saved = mount({ provider: 'anthropic', anthropic: { base_url: 'https://proxy.example.com', models: ['m-1'] } });
    await type(byId('settings-assistant-base')!, '  ');
    expect(saved.at(-1)?.anthropic).toEqual({ models: ['m-1'] });
  });

  it('ollama asks for no key', async () => {
    mount({ provider: 'ollama' });
    await waitFor(() => expect(byId('settings-assistant-kind')?.dataset.kind).toBe('ollama'));
    expect(byId('settings-assistant-key')).toBeNull();
    expect(calls('ai_key_state')).toEqual([]);
  });

  it('a key state failure other than no workspace leaves the key field usable', async () => {
    mount({ provider: 'openai' }, () => {
      throw { code: 'engine.internal', message: 'boom', detail: { message: 'boom' } };
    });
    await waitFor(() => expect(calls('ai_key_state')).toHaveLength(1));
    const key = byId('settings-assistant-key') as HTMLInputElement;
    await waitFor(() => expect(key.disabled).toBe(false));
    expect(byId('settings-assistant-key-hint')).toBeNull();
    expect(byId('settings-assistant-key-saved')).toBeNull();
  });
});

describe('idle timeout', () => {
  it.for(['3601', '1.5', ''])('refuses %j without saving', async (raw) => {
    const saved = mount({ provider: 'gateway', gateway: { base_url: GATEWAY, auth_scheme: 'bearer' } });
    await type(byId('settings-assistant-idle')!, raw);
    expect(byId('settings-assistant-idle-error')?.textContent?.trim()).toBe(tCode('ai.timeout_invalid', { secs: raw }));
    expect(saved).toEqual([]);
  });
});
