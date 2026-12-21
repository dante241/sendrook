<script module lang="ts">
  import type { IconName } from '../../ui/icons';

  export const SECTION_IDS = ['general', 'appearance', 'language', 'network', 'privacy', 'shortcuts', 'data', 'assistant'] as const;
  export type SectionId = (typeof SECTION_IDS)[number];

  export interface SectionInfo {
    id: SectionId;
    icon: IconName;
    /** Tile colour; blue when omitted. */
    color?: 'gray' | 'green' | 'orange' | 'purple' | 'teal';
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
    {
      id: 'appearance',
      icon: 'eye',
      rows: ['settings-theme', 'settings-color-theme', 'settings-font', 'settings-font-size', 'settings-zoom'],
    },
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
    { id: 'privacy', icon: 'shield-check', color: 'green', rows: ['settings-allow-outside', 'settings-updates-check'] },
    { id: 'shortcuts', icon: 'terminal', color: 'gray', rows: ['shortcuts-editor-title'] },
    {
      id: 'data',
      icon: 'layers',
      color: 'orange',
      rows: [
        'settings-data-dir',
        'settings-history',
        'settings-history-per-request',
        'settings-history-body-kb',
        'settings-cookies',
        'settings-history-clear',
      ],
    },
    {
      id: 'assistant',
      icon: 'sparkles',
      color: 'purple',
      rows: [
        'settings-assistant-provider',
        'settings-assistant-base-url',
        'settings-assistant-key',
        'settings-assistant-scheme',
        'settings-assistant-headers',
        'settings-assistant-models',
        'settings-assistant-test',
        'settings-assistant-idle',
        'settings-assistant-mcp',
      ],
    },
  ];
</script>

<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { onMount } from 'svelte';
  import type {
    ClientCert,
    Diagnostic_Serialize,
    ErrorInfo,
    FileChangePolicy,
    HistorySettings_Serialize,
    RequestSettings_Serialize,
    Theme,
    ThemeCatalog,
  } from '../../bindings';
  import { available, t, tCode } from '../../i18n';
  import { formatDay, formatSize } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { settings, type UserSettings } from '../../stores/settings';
  import { DEFAULT_COLOR_THEME, THEMES_CHANGED } from '../../styles/window-look';
  import { notify } from '../../stores/notify';
  import Alert from '../../ui/Alert.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Empty from '../../ui/Empty.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Switch from '../../ui/Switch.svelte';
  import Table from '../../ui/Table.svelte';
  import ShortcutEditor from '../shortcuts/ShortcutEditor.svelte';
  import AssistantSettings from './AssistantSettings.svelte';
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
  let dataDirWarnings = $state<Diagnostic_Serialize[]>([]);
  let historyError = $state<ErrorInfo | null>(null);
  /** A Sendrook window is open to run Cookies › Manage… in; asked again whenever this window is focused. */
  let hasMain = $state(true);
  /** The installed color themes and the one in use; `null` until `theme_list` answers. */
  let catalog = $state<ThemeCatalog | null>(null);

  onMount(() => {
    let stop: (() => void) | null = null;
    let gone = false;
    void ipc
      .listen<ThemeCatalog>(THEMES_CHANGED, (next) => (catalog = next))
      .then((un) => (gone ? un() : (stop = un)))
      .catch((e) => notify.error(errorInfo(e)));
    ipc
      .call('theme_list')
      .then((next) => (catalog ??= next))
      .catch((e) => notify.error(errorInfo(e)));
    ipc
      .call('app_info')
      .then((info) => {
        dataDir = info.data_dir;
        dataDirWarnings = info.data_dir_warnings;
        historyError = info.history_error;
      })
      .catch((e) => notify.error(errorInfo(e)));
    void checkMain();
    return () => {
      gone = true;
      stop?.();
    };
  });

  /** Saves the picked color theme; the default one is saved as no theme at all. */
  function setColorTheme(id: string) {
    settings.update(({ color_theme: _, ...rest }) => (id === DEFAULT_COLOR_THEME ? rest : { ...rest, color_theme: id }));
  }

  async function manageThemes() {
    try {
      await ipc.call('window_open_extensions', { item: 'themes' });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function checkMain() {
    try {
      hasMain = await ipc.call('window_has_main');
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  type Limit = 'max_days' | 'max_entries' | 'per_request' | 'max_body_bytes';
  /** Each history limit: the range the engine accepts (in stored units), the shown unit and the row label. */
  const LIMITS: Record<Limit, { min: number; max: number; unit: number; label: string }> = {
    max_days: { min: 1, max: 365, unit: 1, label: 'settings-history-days' },
    max_entries: { min: 1, max: 50_000, unit: 1, label: 'settings-history-entries' },
    per_request: { min: 2, max: 50, unit: 1, label: 'settings-history-per-request' },
    max_body_bytes: { min: 1024, max: 10 * MIB, unit: 1024, label: 'settings-history-body-kb' },
  };
  /** The limit last typed out of range; it is not saved and its field says why. */
  let invalid = $state<Limit | null>(null);

  function limitError(field: Limit): string {
    const { min, max, unit, label } = LIMITS[field];
    return tCode('settings.invalid_history_limit', { field: t(label), min: min / unit, max: max / unit });
  }

  /** Saves the history limit typed into `input` when it changed and is in range. */
  function setLimit(history: HistorySettings_Serialize, field: Limit, input: HTMLInputElement) {
    const { min, max, unit } = LIMITS[field];
    const raw = input.value.trim();
    const value = Math.round(Number(raw) * unit);
    if (raw === '' || !Number.isFinite(value) || value < min || value > max) {
      invalid = field;
      return;
    }
    if (invalid === field) invalid = null;
    if (value !== history[field]) settings.update((s) => ({ ...s, history: { ...s.history, [field]: value } }));
  }

  /** The trusted workspace row picked for Revoke Trust, by id. */
  let pickedTrust = $state<string | null>(null);

  /** The folder name of a workspace root (its last path segment). */
  function rootName(root: string): string {
    return root.split(/[\\/]/).filter(Boolean).at(-1) ?? root;
  }

  /** Saves the trusted list without `id`; the engine checks the revision, so a stale list is reloaded. */
  function revokeTrust(id: string) {
    pickedTrust = null;
    void settings.update((cur) => ({ ...cur, trusted_workspaces: (cur.trusted_workspaces ?? []).filter((w) => w.id !== id) }));
  }

  /** The data folder change waiting for its confirmation: a picked folder, or `null` for the default one. */
  let moving = $state<{ path: string | null } | null>(null);
  let clearing = $state(false);

  async function pickDataDir() {
    const path = await open({ multiple: false, directory: true, title: t('settings-data-dir-pick') });
    if (typeof path === 'string') moving = { path };
  }

  async function moveDataDir() {
    const target = moving;
    moving = null;
    if (!target) return;
    try {
      await ipc.call('app_data_dir_set', { path: target.path, expectedRevision: settings.snapshot()?.revision ?? 0 });
    } catch (e) {
      notify.error(errorInfo(e));
      return;
    }
    await ipc.call('app_restart').catch((e) => notify.error(errorInfo(e)));
  }

  async function clearHistory() {
    clearing = false;
    try {
      const count = await ipc.call('history_clear', { scope: { scope: 'all' } });
      notify.status('settings-history-cleared', { count });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function manageCookies() {
    if (!hasMain) return;
    try {
      await ipc.call('window_run_command', { command: 'cookies-open' });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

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

  /** Turns the automatic update check on or off, keeping the skipped version. */
  function setUpdateCheck(check: boolean) {
    settings.update((s) => ({ ...s, updates: { skipped_version: null, ...s.updates, check } }));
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

<svelte:window onfocus={checkMain} />

{#snippet limit(history: HistorySettings_Serialize, field: Limit, testid: string, value: number)}
  <input
    data-testid={testid}
    class={['input mono num', field === 'max_entries' ? 'entries' : 'short', invalid === field && 'err']}
    type="number"
    step="1"
    aria-label={t(LIMITS[field].label)}
    aria-invalid={invalid === field}
    aria-describedby={invalid === field ? `${uid}-limit-err` : undefined}
    {value}
    onblur={(e) => setLimit(history, field, e.currentTarget)}
    onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
  />
{/snippet}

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
          {@const forced = catalog?.active.forced ?? null}
          <Card>
            <FormRow label={t('settings-theme')} id="{uid}-theme">
              <PopUp
                testid="settings-theme"
                value={s.theme}
                options={THEMES.map((theme) => ({ value: theme, label: t(`settings-theme-${theme.toLowerCase()}`) }))}
                aria-labelledby="{uid}-theme"
                aria-describedby={forced ? `${uid}-theme-forced` : undefined}
                disabled={forced !== null}
                onchange={(theme) => change({ theme })}
              />
            </FormRow>
            {#if forced && catalog}
              <p class="help forced" id="{uid}-theme-forced" data-testid="settings-theme-forced">
                {t('settings-theme-forced', { name: catalog.active.info.name, mode: forced.toLowerCase() })}
              </p>
            {/if}
          </Card>
          <Card>
            <FormRow label={t('settings-color-theme')} hint={t('settings-color-theme-caption')} id="{uid}-color-theme">
              <span class="theme-pick">
                <PopUp
                  testid="settings-color-theme"
                  value={catalog?.active.info.id ?? ''}
                  options={(catalog?.themes ?? []).map((theme) => ({ value: theme.id, label: theme.name }))}
                  aria-labelledby="{uid}-color-theme"
                  onchange={setColorTheme}
                />
              </span>
              <Button testid="settings-color-theme-manage" variant="link" onclick={manageThemes}>{t('settings-color-theme-manage')}</Button>
            </FormRow>
          </Card>
          <Card>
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
          {@const trusted = s.trusted_workspaces ?? []}
          {@const picked = trusted.find((w) => w.id === pickedTrust) ?? null}
          <Card>
            <FormRow label={t('settings-allow-outside')} hint={t('settings-allow-outside-hint')}>
              <Switch
                testid="settings-allow-outside"
                checked={s.allow_outside_workspace}
                label={t('settings-allow-outside')}
                onchange={(e) => change({ allow_outside_workspace: e.currentTarget.checked })}
              />
            </FormRow>
            <FormRow label={t('settings-updates-check')} hint={t('settings-updates-check-hint')}>
              <Switch
                testid="settings-update-check"
                checked={s.updates?.check ?? true}
                label={t('settings-updates-check')}
                onchange={(e) => setUpdateCheck(e.currentTarget.checked)}
              />
            </FormRow>
          </Card>
          <Card>
            <div class="trusted-clip">
              {#if trusted.length === 0}
                <Empty data-testid="settings-trusted-empty">{t('settings-trusted-empty')}</Empty>
              {:else}
                <Table testid="settings-trusted-table" aria-label={t('settings-trusted-col-workspace')}>
                  <thead>
                    <tr>
                      <th>{t('settings-trusted-col-workspace')}</th>
                      <th class="trusted-date">{t('settings-trusted-col-date')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each trusted as w (w.id)}
                      {@const on = picked?.id === w.id}
                      <tr data-testid="settings-trusted-row" class:on aria-selected={on} onclick={() => (pickedTrust = w.id)}>
                        <td>{rootName(w.root)} <span class="dim mono" title={w.root}>{w.root}</span></td>
                        <td><span class={{ dim: !on }}>{formatDay(w.trusted_unix_ms / 1000)}</span></td>
                      </tr>
                    {/each}
                  </tbody>
                </Table>
              {/if}
              <div class="bar bot">
                <Button size="sm" testid="settings-trusted-revoke" disabled={!picked} onclick={() => picked && revokeTrust(picked.id)}>
                  {t('settings-trusted-revoke')}
                </Button>
              </div>
            </div>
          </Card>
        {:else if id === 'data'}
          {@const h = s.history}
          {#if dataDirWarnings.length > 0}
            <Card testid="settings-data-dir-warning" role="status">
              {#each dataDirWarnings as warning, i (i)}
                <p class="help warn"><Icon name="triangle-alert" size={14} />{tCode(warning.code, warning.args)}</p>
              {/each}
            </Card>
          {/if}
          {#if historyError}
            <Card testid="settings-history-unavailable" role="status">
              <p class="help err">
                <Icon name="circle-alert" size={14} />
                <span>{tCode(historyError.code, { message: historyError.message, ...historyError.detail })}</span>
                <span class="mono">{historyError.code}</span>
              </p>
            </Card>
          {/if}
          <Card>
            <FormRow label={t('settings-data-dir')} hint={dataDir} hintMono testid="settings-data-dir">
              <Button testid="settings-data-dir-reveal" onclick={revealDataDir}>{t('settings-data-dir-reveal')}</Button>
              {#if s.data_dir}
                <Button testid="settings-data-dir-reset" onclick={() => (moving = { path: null })}>{t('settings-data-dir-reset')}</Button>
              {/if}
              <Button testid="settings-data-dir-change" onclick={pickDataDir}>{t('settings-data-dir-change')}</Button>
            </FormRow>
            <FormRow label={t('settings-history')} hint={t('settings-history-hint', { size: formatSize(h.max_body_bytes) })}>
              {@render limit(h, 'max_days', 'settings-history-days', h.max_days)}
              <span class="cap">{t('settings-history-days-unit')}</span>
              {@render limit(h, 'max_entries', 'settings-history-entries', h.max_entries)}
              <span class="cap">{t('settings-history-entries-unit')}</span>
            </FormRow>
            <FormRow label={t('settings-history-per-request')}>
              {@render limit(h, 'per_request', 'settings-history-per-request', h.per_request)}
            </FormRow>
            <FormRow label={t('settings-history-body-kb')}>
              {@render limit(h, 'max_body_bytes', 'settings-history-body-kb', h.max_body_bytes / 1024)}
              <span class="cap">{t('settings-unit-kb')}</span>
            </FormRow>
            {#if invalid}
              <p class="help err limit-err" id="{uid}-limit-err" role="alert">{limitError(invalid)}</p>
            {/if}
            <FormRow label={t('settings-cookies')} hint={hasMain ? t('settings-cookies-hint') : t('settings-cookies-no-window')}>
              <Button
                testid="settings-cookies-manage"
                disabled={!hasMain}
                title={hasMain ? undefined : t('settings-cookies-no-window')}
                onclick={manageCookies}>{t('settings-cookies-manage')}</Button
              >
            </FormRow>
            <FormRow label={t('settings-history-clear')}>
              <Button testid="settings-history-clear" variant="danger" disabled={historyError !== null} onclick={() => (clearing = true)}
                >{t('settings-history-clear-button')}</Button
              >
            </FormRow>
          </Card>
        {:else if id === 'assistant'}
          <AssistantSettings settings={s} onchange={(ai) => settings.update((cur) => ({ ...cur, ai }))} />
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

{#if moving}
  {@const target = moving.path}
  <Alert
    testid="data-dir-alert"
    titleKey="settings-data-dir-alert-title"
    message={target === null ? t('settings-data-dir-alert-reset') : t('settings-data-dir-alert-message', { path: target })}
    actions={[
      { labelKey: 'settings-cancel', variant: 'normal', testid: 'data-dir-cancel', cancel: true, run: () => (moving = null) },
      { labelKey: 'settings-data-dir-alert-confirm', variant: 'default', testid: 'data-dir-confirm', run: moveDataDir },
    ]}
    onclose={() => (moving = null)}
  />
{/if}

{#if clearing}
  <Alert
    testid="history-clear-alert"
    titleKey="settings-history-clear-title"
    message={t('settings-history-clear-message')}
    actions={[
      { labelKey: 'settings-cancel', variant: 'normal', testid: 'history-clear-cancel', cancel: true, run: () => (clearing = false) },
      { labelKey: 'settings-history-clear-confirm', variant: 'danger', testid: 'history-clear-confirm', run: clearHistory },
    ]}
    onclose={() => (clearing = false)}
  />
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
  .num.short {
    inline-size: calc(var(--s1) * 11.5);
  }
  .num.entries {
    inline-size: calc(var(--s1) * 15);
  }
  .wide {
    flex: 1 1 calc(var(--s1) * 60);
  }
  .help.warn {
    display: flex;
    gap: var(--s1);
    align-items: center;
    color: var(--warn);
  }
  .help {
    margin: 0;
  }
  .limit-err,
  .forced {
    padding: 0 var(--s3) var(--s2);
  }
  /* The kit PopUp's `.pop` class is styled only by the kit (ui-consistency guard), so the wrapper holds the
     160 px minimum and the pop-up fills it. */
  .theme-pick {
    display: flex;
    min-inline-size: calc(var(--s1) * 40);
  }
  .theme-pick > :global(*) {
    flex: 1;
    min-inline-size: 0;
  }
  .trusted-clip {
    border-radius: inherit;
    overflow: hidden;
  }
  .trusted-date {
    inline-size: calc(var(--s1) * 35);
  }
</style>
