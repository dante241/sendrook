<script module lang="ts">
  import type { IconName } from '../../ui/icons';

  export const SECTION_IDS = ['general', 'appearance', 'language', 'network', 'privacy', 'shortcuts'] as const;
  export type SectionId = (typeof SECTION_IDS)[number];

  export interface SectionInfo {
    id: SectionId;
    icon: IconName;
    /** Tile colour; blue when omitted. */
    color?: 'gray' | 'green' | 'teal';
    /** Fluent keys of the row labels inside, which the settings search looks through. */
    rows: readonly string[];
  }

  /** The sections in sidebar order; each is named by `settings-section-<id>`. */
  export const SECTIONS: readonly SectionInfo[] = [
    {
      id: 'general',
      icon: 'settings',
      color: 'gray',
      rows: [
        'settings-timeout',
        'settings-redirects',
        'settings-verify-tls',
        'settings-decompress',
        'settings-display-limit',
        'settings-file-change',
      ],
    },
    { id: 'appearance', icon: 'eye', rows: ['settings-theme', 'settings-font', 'settings-font-size', 'settings-zoom'] },
    { id: 'language', icon: 'globe', rows: ['settings-language'] },
    {
      id: 'network',
      icon: 'arrow-left-right',
      color: 'teal',
      rows: [
        'settings-network-proxy-mode',
        'settings-network-proxy-url',
        'settings-network-proxy-password',
        'settings-network-no-proxy',
        'settings-network-pac-url',
        'settings-network-ca',
        'settings-network-certs',
        'settings-proxy',
        'settings-ca',
        'settings-client-cert',
      ],
    },
    { id: 'privacy', icon: 'shield-check', color: 'green', rows: ['settings-allow-outside', 'settings-data-dir'] },
    { id: 'shortcuts', icon: 'terminal', color: 'gray', rows: ['shortcuts-editor-title'] },
  ];
</script>

<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { onMount } from 'svelte';
  import type { ClientCert, FileChangePolicy, RequestSettings_Serialize, Theme } from '../../bindings';
  import { available, t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { settings, type UserSettings } from '../../stores/settings';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Switch from '../../ui/Switch.svelte';
  import ShortcutEditor from '../shortcuts/ShortcutEditor.svelte';
  import NetworkSettings from './NetworkSettings.svelte';

  // Per-machine preferences, one pane per section; every change is applied and saved at once through
  // `settings_set`. The settings window shows the pane of its selected `section`; without one, every
  // pane follows the other under its own heading.
  let { section }: { section?: SectionId } = $props();

  const uid = $props.id();
  const MIB = 1024 * 1024;
  const THEMES: Theme[] = ['System', 'Light', 'Dark'];
  const FILE_CHANGE: FileChangePolicy[] = ['ask', 'keep_mine', 'reload_if_clean'];
  /** The engine's own defaults, for settings this machine leaves unset. */
  const DEFAULT_MAX_REDIRECTS = 10;
  const DEFAULT_SPILL_BYTES = 10 * MIB;
  const ZOOMS = [75, 90, 100, 110, 125, 150, 175, 200];
  // Every language with a `locales/<lang>/` directory, named in its own language (so not translated).
  const LANGUAGES: [string, string][] = available.map((code) => [
    code,
    new Intl.DisplayNames([code], { type: 'language' }).of(code) ?? code,
  ]);

  const shown = $derived<readonly SectionId[]>(section ? [section] : SECTION_IDS);

  let dataDir = $state('');

  onMount(() => {
    ipc
      .call('app_info')
      .then((info) => (dataDir = info.data_dir))
      .catch((e) => notify.error(errorInfo(e)));
  });

  /** Top-level settings edited here (`defaults` goes through `setDefault`, shortcuts and network their own way). */
  type Edited =
    | 'language'
    | 'theme'
    | 'editor_font'
    | 'editor_font_size'
    | 'ui_zoom_pct'
    | 'ca_cert_path'
    | 'display_limit_bytes'
    | 'allow_outside_workspace'
    | 'http'
    | 'file_change';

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
    return (e.currentTarget as HTMLInputElement).value.trim();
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

  /** The zoom steps offered, with the current zoom among them even when set to another value. */
  function zooms(current: number): { value: string; label: string }[] {
    const steps = ZOOMS.includes(current) ? ZOOMS : [...ZOOMS, current].sort((a, b) => a - b);
    return steps.map((pct) => ({ value: String(pct), label: t('settings-zoom-pct', { pct }) }));
  }

  async function pickCa() {
    const path = await open({ multiple: false, directory: false, title: t('settings-ca-pick') });
    if (typeof path === 'string') change({ ca_cert_path: path });
  }

  async function revealDataDir() {
    try {
      await ipc.call('app_reveal_data_dir');
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

{#if $settings}
  {@const s = $settings}
  <div class="panes">
    {#each shown as id (id)}
      <section class="pane" aria-labelledby={section ? undefined : `${uid}-${id}`}>
        {#if !section}<h2 class="h2" id="{uid}-{id}">{t(`settings-section-${id}`)}</h2>{/if}

        {#if id === 'general'}
          <Card>
            <FormRow label={t('settings-timeout')} hint={t('settings-timeout-hint')} id="{uid}-timeout">
              <input
                data-testid="settings-timeout"
                class="input mono num timeout"
                type="number"
                min="0"
                step="1"
                aria-labelledby="{uid}-timeout"
                value={s.defaults.timeout_ms ?? ''}
                onchange={(e) => {
                  const ms = number(e);
                  setDefault('timeout_ms', ms === null ? undefined : Math.max(0, Math.round(ms)));
                }}
              />
              <span class="cap">{t('settings-unit-ms')}</span>
            </FormRow>
            <FormRow label={t('settings-redirects')} id="{uid}-redirects">
              <input
                data-testid="settings-max-redirects"
                class="input mono num redirects"
                type="number"
                min="0"
                step="1"
                aria-label={t('settings-max-redirects')}
                disabled={!(s.defaults.follow_redirects ?? true)}
                value={s.defaults.max_redirects ?? DEFAULT_MAX_REDIRECTS}
                onchange={(e) => {
                  const n = number(e);
                  setDefault('max_redirects', n === null ? undefined : Math.max(0, Math.round(n)));
                }}
              />
              <span class="cap">{t('settings-unit-max')}</span>
              <Switch
                testid="settings-follow-redirects"
                checked={s.defaults.follow_redirects ?? true}
                label={t('settings-redirects')}
                onchange={(e) => setDefault('follow_redirects', e.currentTarget.checked)}
              />
            </FormRow>
            <FormRow label={t('settings-verify-tls')}>
              <Switch
                testid="settings-verify-tls"
                checked={s.defaults.verify_tls ?? true}
                label={t('settings-verify-tls')}
                onchange={(e) => setDefault('verify_tls', e.currentTarget.checked)}
              />
            </FormRow>
            <FormRow label={t('settings-decompress')} hint={t('settings-decompress-hint')}>
              <Switch
                testid="settings-decompress"
                checked={s.http?.decompress ?? true}
                label={t('settings-decompress')}
                onchange={(e) => change({ http: { ...(s.http ?? {}), decompress: e.currentTarget.checked } })}
              />
            </FormRow>
          </Card>
          <Card>
            <FormRow
              label={t('settings-display-limit')}
              hint={t('settings-display-limit-hint', { mb: (s.defaults.spill_bytes ?? DEFAULT_SPILL_BYTES) / MIB })}
              id="{uid}-limit"
            >
              <input
                data-testid="settings-display-limit"
                class="input mono num limit"
                type="number"
                min="0.1"
                step="any"
                aria-labelledby="{uid}-limit"
                value={s.display_limit_bytes / MIB}
                onchange={(e) => {
                  const mb = number(e);
                  if (mb !== null && mb > 0) change({ display_limit_bytes: Math.round(mb * MIB) });
                }}
              />
              <span class="cap">{t('settings-unit-mb')}</span>
            </FormRow>
            <FormRow label={t('settings-file-change')} id="{uid}-file-change">
              <PopUp
                testid="settings-file-change"
                value={s.file_change}
                options={FILE_CHANGE.map((policy) => ({ value: policy, label: t(`settings-file-change-${policy}`) }))}
                aria-labelledby="{uid}-file-change"
                onchange={(file_change) => change({ file_change })}
              />
            </FormRow>
          </Card>
        {:else if id === 'appearance'}
          <Card>
            <FormRow label={t('settings-theme')} id="{uid}-theme">
              <PopUp
                testid="settings-theme"
                value={s.theme}
                options={THEMES.map((theme) => ({ value: theme, label: t(`settings-theme-${theme.toLowerCase()}`) }))}
                aria-labelledby="{uid}-theme"
                onchange={(theme) => change({ theme })}
              />
            </FormRow>
            <FormRow label={t('settings-font')} id="{uid}-font">
              <input
                data-testid="settings-font"
                class="input wide"
                type="text"
                spellcheck="false"
                placeholder={t('settings-font-placeholder')}
                aria-labelledby="{uid}-font"
                value={s.editor_font ?? ''}
                onchange={(e) => change({ editor_font: text(e) || null })}
              />
            </FormRow>
            <FormRow label={t('settings-font-size')} id="{uid}-size">
              <input
                data-testid="settings-font-size"
                class="input mono num"
                type="number"
                min="8"
                max="40"
                step="1"
                aria-labelledby="{uid}-size"
                value={s.editor_font_size}
                onchange={(e) => {
                  const px = number(e);
                  if (px !== null && px > 0) change({ editor_font_size: Math.round(px) });
                }}
              />
              <span class="cap">{t('settings-unit-px')}</span>
            </FormRow>
            <FormRow label={t('settings-zoom')} id="{uid}-zoom">
              <PopUp
                testid="settings-zoom"
                value={String(s.ui_zoom_pct)}
                options={zooms(s.ui_zoom_pct)}
                aria-labelledby="{uid}-zoom"
                onchange={(pct) => change({ ui_zoom_pct: Number(pct) })}
              />
            </FormRow>
          </Card>
        {:else if id === 'language'}
          <Card>
            <FormRow label={t('settings-language')} id="{uid}-language">
              <PopUp
                testid="settings-language"
                value={s.language ?? 'system'}
                options={[
                  { value: 'system', label: t('settings-language-system') },
                  ...LANGUAGES.map(([code, name]) => ({ value: code, label: name })),
                ]}
                aria-labelledby="{uid}-language"
                onchange={(value) => change({ language: value === 'system' ? null : value })}
              />
            </FormRow>
          </Card>
          <p class="cap caption">{t('settings-language-note')}</p>
        {:else if id === 'network'}
          <NetworkSettings settings={s} onchange={(network) => settings.update((cur) => ({ ...cur, network }))} />
          <h3 class="h2">{t('settings-section-requests')}</h3>
          <Card>
            <FormRow label={t('settings-proxy')} hint={t('settings-proxy-hint')} id="{uid}-proxy">
              <input
                data-testid="settings-proxy"
                class="input mono wide"
                type="text"
                spellcheck="false"
                placeholder={t('settings-proxy-placeholder')}
                aria-labelledby="{uid}-proxy"
                value={s.defaults.proxy ?? ''}
                onchange={(e) => setDefault('proxy', text(e) || undefined)}
              />
            </FormRow>
            <FormRow label={t('settings-ca')} id="{uid}-ca">
              <input
                data-testid="settings-ca"
                class="input mono wide"
                type="text"
                spellcheck="false"
                placeholder={t('settings-ca-placeholder')}
                aria-labelledby="{uid}-ca"
                value={s.ca_cert_path ?? ''}
                onchange={(e) => change({ ca_cert_path: text(e) || null })}
              />
              <Button onclick={pickCa}>{t('settings-browse')}</Button>
            </FormRow>
            <FormRow label={t('settings-client-cert')} testid="settings-client-cert">
              <input
                class="input mono wide"
                type="text"
                spellcheck="false"
                aria-label={t('settings-client-cert-path')}
                placeholder={t('settings-client-cert-path')}
                value={s.defaults.client_cert?.cert_path ?? ''}
                onchange={(e) => setCert(s.defaults.client_cert, 'cert_path', text(e))}
              />
              <input
                class="input mono wide"
                type="text"
                spellcheck="false"
                aria-label={t('settings-client-key-path')}
                placeholder={t('settings-client-key-path')}
                value={s.defaults.client_cert?.key_path ?? ''}
                onchange={(e) => setCert(s.defaults.client_cert, 'key_path', text(e))}
              />
            </FormRow>
          </Card>
        {:else if id === 'privacy'}
          <Card>
            <FormRow label={t('settings-allow-outside')} hint={t('settings-allow-outside-hint')}>
              <Switch
                testid="settings-allow-outside"
                checked={s.allow_outside_workspace}
                label={t('settings-allow-outside')}
                onchange={(e) => change({ allow_outside_workspace: e.currentTarget.checked })}
              />
            </FormRow>
            <FormRow label={t('settings-data-dir')} id="{uid}-data">
              <input
                data-testid="settings-data-dir"
                class="input mono wide"
                type="text"
                readonly
                aria-labelledby="{uid}-data"
                value={dataDir}
              />
              <Button testid="settings-open-data-dir" onclick={revealDataDir}>{t('settings-open-data-dir')}</Button>
            </FormRow>
          </Card>
        {:else}
          <ShortcutEditor
            overrides={s.shortcuts ?? {}}
            onchange={(next) => settings.update((cur) => ({ ...cur, shortcuts: next as NonNullable<UserSettings['shortcuts']> }))}
          />
        {/if}
      </section>
    {/each}
  </div>
{/if}

<style>
  .panes,
  .pane {
    display: flex;
    flex-direction: column;
    gap: var(--s4);
  }
  .panes {
    gap: var(--s6);
  }
  h3 {
    margin: var(--s2) var(--s1) 0;
  }
  .num {
    inline-size: calc(var(--s1) * 24);
    font-variant-numeric: tabular-nums;
  }
  .num.timeout {
    inline-size: calc(var(--s1) * 22.5);
  }
  .num.redirects {
    inline-size: calc(var(--s1) * 12.5);
  }
  .num.limit {
    inline-size: calc(var(--s1) * 15);
  }
  .wide {
    flex: 1 1 calc(var(--s1) * 60);
  }
  input[readonly] {
    background: var(--bg-3);
    color: var(--fg-2);
  }
</style>
