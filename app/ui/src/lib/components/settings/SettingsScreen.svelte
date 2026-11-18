<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { onMount } from 'svelte';
  import type { ClientCert, RequestSettings_Serialize, Theme } from '../../bindings';
  import { available, t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { settings, type UserSettings } from '../../stores/settings';
  import { toasts } from '../../stores/toasts';
  import Modal from '../common/Modal.svelte';
  import NetworkSettings from './NetworkSettings.svelte';

  // Per-machine preferences; every change is applied and saved at once through `settings_set`.
  let { onclose }: { onclose: () => void } = $props();

  const MIB = 1024 * 1024;
  const THEMES: Theme[] = ['System', 'Light', 'Dark'];
  // Every language with a `locales/<lang>/` directory, named in its own language (so not translated).
  const LANGUAGES: [string, string][] = available.map((code) => [
    code,
    new Intl.DisplayNames([code], { type: 'language' }).of(code) ?? code,
  ]);

  let dataDir = $state('');

  onMount(() => {
    ipc
      .call('app_info')
      .then((info) => (dataDir = info.data_dir))
      .catch((e) => toasts.error(errorInfo(e)));
  });

  /** Top-level settings edited on this screen (`defaults` goes through `setDefault`). */
  type Edited =
    | 'language'
    | 'theme'
    | 'editor_font'
    | 'editor_font_size'
    | 'ui_zoom_pct'
    | 'ca_cert_path'
    | 'display_limit_bytes'
    | 'allow_outside_workspace';

  function change(patch: Partial<Pick<UserSettings, Edited>>) {
    settings.update((s) => ({ ...s, ...patch }));
  }

  /** Sets (or, with `undefined`, removes) one of the default request settings. */
  function setDefault<K extends keyof RequestSettings_Serialize>(key: K, value: RequestSettings_Serialize[K] | undefined) {
    settings.update((s) => {
      const defaults = { ...s.defaults };
      if (value === undefined) delete defaults[key];
      else defaults[key] = value;
      return { ...s, defaults };
    });
  }

  function text(e: Event): string {
    return (e.currentTarget as HTMLInputElement | HTMLSelectElement).value.trim();
  }

  /** The number typed into a field, or `null` when it is empty or not a number. */
  function number(e: Event): number | null {
    const raw = text(e);
    const n = Number(raw);
    return raw === '' || !Number.isFinite(n) ? null : n;
  }

  function setCert(current: ClientCert | undefined, part: 'cert_path' | 'key_path', value: string) {
    const cert = { cert_path: current?.cert_path ?? '', key_path: current?.key_path ?? '', [part]: value };
    setDefault('client_cert', cert.cert_path || cert.key_path ? cert : undefined);
  }

  async function pickCa() {
    const path = await open({ multiple: false, directory: false, title: t('settings-ca-pick') });
    if (typeof path === 'string') change({ ca_cert_path: path });
  }

  async function revealDataDir() {
    try {
      await ipc.call('app_reveal_data_dir');
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }
</script>

<Modal title={t('app-settings-title')} testid="settings-screen" {onclose}>
  {#if $settings}
    {@const s = $settings}
    <div class="settings">
      <section>
        <h3>{t('settings-section-requests')}</h3>
        <label class="field">
          <span>{t('settings-proxy')}</span>
          <input
            data-testid="settings-proxy"
            type="text"
            class="mono"
            spellcheck="false"
            placeholder={t('settings-proxy-placeholder')}
            value={s.defaults.proxy ?? ''}
            onchange={(e) => setDefault('proxy', text(e) || undefined)}
          />
          <small>{t('settings-proxy-hint')}</small>
        </label>
        <label class="field">
          <span>{t('settings-timeout')}</span>
          <span class="unit">
            <input
              data-testid="settings-timeout"
              type="number"
              min="0"
              step="1"
              value={s.defaults.timeout_ms ?? ''}
              onchange={(e) => {
                const ms = number(e);
                setDefault('timeout_ms', ms === null ? undefined : Math.max(0, Math.round(ms)));
              }}
            />
            <span>{t('settings-unit-ms')}</span>
          </span>
          <small>{t('settings-timeout-hint')}</small>
        </label>
        <div class="field">
          <label for="settings-ca">{t('settings-ca')}</label>
          <span class="unit">
            <input
              id="settings-ca"
              data-testid="settings-ca"
              type="text"
              class="mono"
              spellcheck="false"
              placeholder={t('settings-ca-placeholder')}
              value={s.ca_cert_path ?? ''}
              onchange={(e) => change({ ca_cert_path: text(e) || null })}
            />
            <button type="button" onclick={pickCa}>{t('settings-browse')}</button>
          </span>
        </div>
        <fieldset class="field" data-testid="settings-client-cert">
          <legend>{t('settings-client-cert')}</legend>
          <input
            type="text"
            class="mono"
            spellcheck="false"
            aria-label={t('settings-client-cert-path')}
            placeholder={t('settings-client-cert-path')}
            value={s.defaults.client_cert?.cert_path ?? ''}
            onchange={(e) => setCert(s.defaults.client_cert, 'cert_path', text(e))}
          />
          <input
            type="text"
            class="mono"
            spellcheck="false"
            aria-label={t('settings-client-key-path')}
            placeholder={t('settings-client-key-path')}
            value={s.defaults.client_cert?.key_path ?? ''}
            onchange={(e) => setCert(s.defaults.client_cert, 'key_path', text(e))}
          />
        </fieldset>
      </section>

      <NetworkSettings settings={s} onchange={(network) => settings.update((cur) => ({ ...cur, network }))} />

      <section>
        <h3>{t('settings-section-display')}</h3>
        <label class="field">
          <span>{t('settings-display-limit')}</span>
          <span class="unit">
            <input
              data-testid="settings-display-limit"
              type="number"
              min="0.1"
              step="any"
              value={s.display_limit_bytes / MIB}
              onchange={(e) => {
                const mb = number(e);
                if (mb !== null && mb > 0) change({ display_limit_bytes: Math.round(mb * MIB) });
              }}
            />
            <span>{t('settings-unit-mb')}</span>
          </span>
          <small>{t('settings-display-limit-hint')}</small>
        </label>
        <label class="field">
          <span>{t('settings-theme')}</span>
          <select
            data-testid="settings-theme"
            value={s.theme}
            onchange={(e) => change({ theme: text(e) as Theme })}
          >
            {#each THEMES as theme (theme)}
              <option value={theme}>{t(`settings-theme-${theme.toLowerCase()}`)}</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span>{t('settings-font')}</span>
          <input
            data-testid="settings-font"
            type="text"
            spellcheck="false"
            placeholder={t('settings-font-placeholder')}
            value={s.editor_font ?? ''}
            onchange={(e) => change({ editor_font: text(e) || null })}
          />
        </label>
        <label class="field">
          <span>{t('settings-font-size')}</span>
          <span class="unit">
            <input
              data-testid="settings-font-size"
              type="number"
              min="8"
              max="40"
              step="1"
              value={s.editor_font_size}
              onchange={(e) => {
                const px = number(e);
                if (px !== null && px > 0) change({ editor_font_size: Math.round(px) });
              }}
            />
            <span>{t('settings-unit-px')}</span>
          </span>
        </label>
        <label class="field">
          <span>{t('settings-zoom')}</span>
          <span class="unit">
            <input
              data-testid="settings-zoom"
              type="number"
              min="50"
              max="200"
              step="10"
              value={s.ui_zoom_pct}
              onchange={(e) => {
                const pct = number(e);
                if (pct !== null && pct > 0) change({ ui_zoom_pct: Math.round(pct) });
              }}
            />
            <span>%</span>
          </span>
        </label>
        <label class="field">
          <span>{t('settings-language')}</span>
          <select
            data-testid="settings-language"
            value={s.language ?? 'system'}
            onchange={(e) => {
              const value = text(e);
              change({ language: value === 'system' ? null : value });
            }}
          >
            <option value="system">{t('settings-language-system')}</option>
            {#each LANGUAGES as [code, name] (code)}
              <option value={code}>{name}</option>
            {/each}
          </select>
        </label>
      </section>

      <section>
        <h3>{t('settings-section-files')}</h3>
        <label class="check">
          <input
            data-testid="settings-allow-outside"
            type="checkbox"
            checked={s.allow_outside_workspace}
            onchange={(e) => change({ allow_outside_workspace: (e.currentTarget as HTMLInputElement).checked })}
          />
          <span>{t('settings-allow-outside')}</span>
        </label>
        <div class="field">
          <label for="settings-data-dir">{t('settings-data-dir')}</label>
          <span class="unit">
            <input id="settings-data-dir" data-testid="settings-data-dir" type="text" class="mono" readonly value={dataDir} />
            <button type="button" data-testid="settings-open-data-dir" onclick={revealDataDir}>
              {t('settings-open-data-dir')}
            </button>
          </span>
        </div>
      </section>
    </div>
  {/if}
</Modal>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: var(--space-7);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }
  h3 {
    margin: 0;
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
    color: var(--color-text-muted);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    border: 0;
    min-inline-size: 0;
  }
  .field > span:first-child,
  .field > label,
  legend {
    padding: 0;
    font-weight: var(--font-weight-medium);
  }
  /* A legend is not a flex item of its fieldset: give it the same gap the other labels get. */
  legend {
    margin-block-end: var(--space-2);
  }
  small {
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
  }
  .unit {
    display: flex;
    gap: var(--space-4);
    align-items: center;
  }
  .unit > input {
    flex: 1;
    min-inline-size: 0;
  }
  .unit > span {
    color: var(--color-text-muted);
  }
  input[type='number'] {
    font-variant-numeric: tabular-nums;
  }
  input[readonly] {
    background: var(--color-surface-2);
    color: var(--color-text-muted);
  }
  .mono {
    font-family: var(--editor-font);
  }
  .check {
    display: inline-flex;
    gap: var(--space-4);
    align-items: center;
  }
</style>
