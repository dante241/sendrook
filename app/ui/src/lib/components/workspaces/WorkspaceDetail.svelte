<script lang="ts">
  import type {
    FileChangePolicy,
    RequestSettings_Deserialize,
    RequestSettings_Serialize,
    WorkspaceEntry,
    WorkspaceInfo_Serialize,
    WorkspaceTrust,
  } from '../../bindings';
  import { t } from '../../i18n';
  import { formatSize } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { settings as userSettings } from '../../stores/settings';
  import { workspaces } from '../../stores/workspaces';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import IconTile from '../../ui/IconTile.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';
  import { basename, pickFolder, shortPath } from '../workspace/switching';
  import TrustAlert from '../trust/TrustAlert.svelte';
  import type { TrustAnswer } from '../../trust';

  // The selected workspace in the workspaces window: its header (Show in Finder, Open / Go to Window)
  // and either the missing-folder banner (Locate…, Remove) or the General, Request defaults, Files and
  // Git and Data on this Mac (its history, Clear History…) cards and the Remove from Recent / Move to
  // Trash… card. Every edit runs its command at once, no Save. A workspace shown in a window can be
  // moved (its windows follow) but not trashed. The Trust card shows whether its scripts are trusted;
  // only the open workspace can be trusted (Trust… asks the trust Alert) or revoked from here.

  let {
    entry,
    info,
    untrusted,
  }: {
    entry: WorkspaceEntry;
    info: WorkspaceInfo_Serialize | null;
    /** Whether the workspace's scripts are not trusted; undefined until known. */
    untrusted?: boolean;
  } = $props();

  const uid = $props.id();
  const path = $derived(entry.path);
  const open = $derived(info?.open ?? entry.open);

  const savedName = $derived(info?.name ?? entry.name);
  let name = $state('');
  /** The name last sent, so Enter followed by blur renames once. */
  let sent: string | null = null;
  $effect.pre(() => {
    name = savedName;
    sent = null;
  });

  let trashing = $state(false);
  /** The open workspace's trust, while the trust Alert asks about it. */
  let asking = $state<WorkspaceTrust | null>(null);

  async function setTrust(decision: 'trust' | 'deny' | 'revoke') {
    try {
      await ipc.call('workspace_trust_set', { decision, path });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function askTrust() {
    try {
      asking = await ipc.call('workspace_trust_get', { path });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  /** Review Scripts… has no scripts to show in this window: it just closes the Alert. */
  function answer(a: TrustAnswer) {
    asking = null;
    if (a !== 'review') void setTrust(a);
  }
  let clearingHistory = $state(false);

  async function clearHistory() {
    clearingHistory = false;
    try {
      await ipc.call('workspaces_history_clear', { path });
    } catch (e) {
      notify.error(errorInfo(e));
      return;
    }
    await workspaces.load();
  }

  async function rename() {
    const next = name.trim();
    if (!next || next === savedName) {
      name = savedName;
      return;
    }
    if (next === sent) return;
    sent = next;
    name = next;
    if (!(await workspaces.rename(path, next))) {
      sent = null;
      name = savedName;
    }
  }

  async function move() {
    const parent = await pickFolder('workspaces-move-pick');
    if (parent) await workspaces.move(path, `${parent.replace(/[\\/]+$/, '')}/${basename(path)}`);
  }

  async function locate() {
    const to = await pickFolder('workspaces-locate-pick');
    if (to) await workspaces.relocate(path, to);
  }

  /** Sends the workspace's request settings with `patch` as the one changed field. */
  function setDefault(settings: RequestSettings_Serialize, patch: RequestSettings_Deserialize) {
    void workspaces.setDefaults(path, { ...settings, ...patch });
  }

  function setTimeoutMs(settings: RequestSettings_Serialize, input: HTMLInputElement) {
    const raw = input.value.trim();
    const ms = raw === '' ? null : Math.round(Number(raw));
    if (ms !== null && !(ms >= 0)) {
      input.value = String(settings.timeout_ms ?? '');
      return;
    }
    if (ms !== (settings.timeout_ms ?? null)) setDefault(settings, { timeout_ms: ms });
  }

  function confirmTrash() {
    trashing = false;
    void workspaces.trash(path);
  }

  const envOptions = $derived([
    { value: '', label: t('workspaces-no-env') },
    ...(info?.environments ?? []).map((e) => ({ value: e.id, label: e.name })),
  ]);
  const FILE_CHANGE: FileChangePolicy[] = ['ask', 'keep_mine', 'reload_if_clean'];
  const fileChangeOptions = $derived([
    { value: '', label: t('workspaces-file-change-default') },
    ...FILE_CHANGE.map((policy) => ({ value: policy, label: t(`settings-file-change-${policy}`) })),
  ]);
  const defaultEnvColor = $derived(info?.environments.find((e) => e.id === info?.default_env)?.color);
</script>

<header class="tbar" data-tauri-drag-region>
  <span class="title" data-tauri-drag-region>
    <b data-testid="wss-title">{savedName}</b>
    <span data-testid="wss-path">{shortPath(path)}</span>
  </span>
  <span class="sp" data-tauri-drag-region></span>
  {#if !entry.missing}
    <Button testid="wss-reveal" onclick={() => workspaces.reveal(path)}>{t('workspaces-reveal')}</Button>
    <Button variant="default" testid="wss-open" onclick={() => workspaces.open(path)}>
      {t(open ? 'workspaces-go-to-window' : 'workspaces-open')}
    </Button>
  {/if}
</header>

<div class="body">
  {#if entry.missing}
    <Card testid="wss-missing" class="box lost" role="status">
      <IconTile name="triangle-alert" color="orange" />
      <b>{t('workspaces-missing-title')}</b>
      <span class="cap">{t('workspaces-missing-body', { path })}</span>
      <span class="acts">
        <Button testid="wss-forget" onclick={() => workspaces.forget(path)}>{t('workspaces-forget-missing')}</Button>
        <Button variant="default" testid="wss-locate" onclick={locate}>{t('workspaces-locate')}</Button>
      </span>
    </Card>
  {:else if info}
    {@const settings = info.settings}
    <section class="group" aria-labelledby="{uid}-general">
      <b class="grp-t" id="{uid}-general">{t('workspaces-general')}</b>
      <Card>
        <FormRow label={t('workspaces-name')} id="{uid}-name">
          <TextField
            testid="wss-name"
            bind:value={name}
            aria-labelledby="{uid}-name"
            onchange={rename}
            onblur={rename}
            onkeydown={(e) => e.key === 'Enter' && rename()}
          />
        </FormRow>
        <FormRow label={t('workspaces-location')} hint={t('workspaces-location-hint')}>
          <span class="mono cap path" data-testid="wss-location">{info.path}</span>
          <Button size="sm" testid="wss-move" onclick={move}>
            {t('workspaces-move')}
          </Button>
        </FormRow>
        <FormRow label={t('workspaces-file-format')}>
          <span class="cap" data-testid="wss-format">
            {t('workspaces-format', { format: info.format_version, requests: info.request_count, envs: info.environments.length })}
          </span>
        </FormRow>
      </Card>
    </section>

    <section class="group" aria-labelledby="{uid}-defaults">
      <b class="grp-t" id="{uid}-defaults">{t('workspaces-defaults')}</b>
      <span class="cap">{t('workspaces-defaults-hint')}</span>
      <Card>
        <FormRow label={t('workspaces-timeout')} id="{uid}-timeout">
          <input
            data-testid="wss-timeout"
            class="input mono num"
            type="number"
            min="0"
            step="1"
            aria-labelledby="{uid}-timeout"
            value={settings.timeout_ms ?? ''}
            onchange={(e) => setTimeoutMs(settings, e.currentTarget)}
          />
          <span class="cap">{t('workspaces-unit-ms')}</span>
        </FormRow>
        <FormRow label={t('workspaces-follow-redirects')}>
          <Switch
            testid="wss-follow-redirects"
            label={t('workspaces-follow-redirects')}
            checked={settings.follow_redirects ?? true}
            onchange={(e) => setDefault(settings, { follow_redirects: e.currentTarget.checked })}
          />
        </FormRow>
        <FormRow label={t('workspaces-verify-tls')}>
          <Switch
            testid="wss-verify-tls"
            label={t('workspaces-verify-tls')}
            checked={settings.verify_tls ?? true}
            onchange={(e) => setDefault(settings, { verify_tls: e.currentTarget.checked })}
          />
        </FormRow>
        <FormRow label={t('workspaces-default-env')} id="{uid}-env">
          {#if defaultEnvColor}<span class={['dotc', `env-${defaultEnvColor}`]} aria-hidden="true"></span>{/if}
          <PopUp
            testid="wss-default-env"
            aria-labelledby="{uid}-env"
            value={info.default_env ?? ''}
            options={envOptions}
            onchange={(id) => workspaces.setDefaultEnv(path, id || null)}
          />
        </FormRow>
      </Card>
    </section>

    <section class="group" aria-labelledby="{uid}-files">
      <b class="grp-t" id="{uid}-files">{t('workspaces-files-git')}</b>
      <Card>
        <FormRow label={t('workspaces-reload')} hint={t('workspaces-reload-hint')}>
          <Switch
            testid="wss-reload"
            label={t('workspaces-reload')}
            checked={info.reload_on_change}
            onchange={(e) => workspaces.setReload(path, e.currentTarget.checked)}
          />
        </FormRow>
        <FormRow label={t('workspaces-file-change')} id="{uid}-file-change">
          <PopUp
            testid="wss-file-change"
            aria-labelledby="{uid}-file-change"
            value={info.file_change ?? ''}
            options={fileChangeOptions}
            onchange={(policy) => workspaces.setFileChange(path, (policy || null) as FileChangePolicy | null)}
          />
        </FormRow>
      </Card>
    </section>

    <section class="group" aria-labelledby="{uid}-trust" data-testid="workspace-trust-group">
      <b class="grp-t" id="{uid}-trust">{t('workspaces-trust-group')}</b>
      <Card>
        {#if untrusted !== undefined}
          <FormRow
            label={t(untrusted ? 'trust-state-untrusted' : 'trust-state-trusted')}
            hint={t(untrusted ? 'trust-explain' : 'trust-explain-trusted')}
          >
            <Button
              size="sm"
              testid="workspace-trust-action"
              disabled={!open}
              title={open ? undefined : t('trust-open-only')}
              onclick={() => (untrusted ? askTrust() : setTrust('revoke'))}
              >{t(untrusted ? 'trust-open' : 'trust-revoke')}</Button
            >
          </FormRow>
        {/if}
      </Card>
    </section>

    <section class="group" aria-labelledby="{uid}-data">
      <b class="grp-t" id="{uid}-data">{t('workspaces-data')}</b>
      <span class="cap">{t('workspaces-data-hint')}</span>
      <Card>
        <FormRow
          label={t('workspaces-history')}
          hint={info.history
            ? t('workspaces-history-summary', {
                count: info.history.entries,
                bytes: formatSize(info.history.bytes),
                days: $userSettings?.history.max_days ?? 0,
              })
            : t('workspaces-history-off')}
          testid="ws-history"
        >
          <Button size="sm" testid="ws-history-clear" disabled={!info.history} onclick={() => (clearingHistory = true)}
            >{t('workspaces-history-clear')}</Button
          >
        </FormRow>
      </Card>
    </section>

    <section class="group" aria-label={t('workspaces-remove-group')}>
      <Card>
        <FormRow label={t('workspaces-forget-title')} hint={t('workspaces-forget-hint')}>
          <Button size="sm" testid="wss-forget" onclick={() => workspaces.forget(path)}>{t('workspaces-forget')}</Button>
        </FormRow>
        <FormRow label={t('workspaces-trash-row')} hint={t('workspaces-trash-hint')}>
          <Button
            size="sm"
            variant="danger"
            testid="wss-trash"
            disabled={open}
            aria-describedby={open ? `${uid}-in-use` : undefined}
            onclick={() => (trashing = true)}>{t('workspaces-trash')}</Button
          >
        </FormRow>
      </Card>
      {#if open}<span class="cap" id="{uid}-in-use" data-testid="wss-in-use-help">{t('workspaces-in-use')}</span>{/if}
    </section>
  {/if}
</div>

{#if asking}
  <TrustAlert trust={asking} name={savedName} onanswer={answer} />
{/if}

{#if trashing}
  <Alert
    testid="wss-trash-alert"
    titleKey="workspaces-trash-title"
    message={t('workspaces-trash-message', { folder: basename(path) })}
    actions={[
      { labelKey: 'workspaces-trash-cancel', variant: 'normal', testid: 'wss-trash-cancel', cancel: true, run: () => (trashing = false) },
      { labelKey: 'workspaces-trash-confirm', variant: 'danger', testid: 'wss-trash-confirm', run: confirmTrash },
    ]}
    onclose={() => (trashing = false)}
  />
{/if}

{#if clearingHistory}
  <Alert
    testid="ws-history-alert"
    titleKey="workspaces-history-clear-title"
    message={t('workspaces-history-clear-message', { folder: basename(path) })}
    actions={[
      {
        labelKey: 'workspaces-history-clear-cancel',
        variant: 'normal',
        testid: 'ws-history-cancel',
        cancel: true,
        run: () => (clearingHistory = false),
      },
      { labelKey: 'workspaces-history-clear-confirm', variant: 'danger', testid: 'ws-history-confirm', run: clearHistory },
    ]}
    onclose={() => (clearingHistory = false)}
  />
{/if}

<style>
  .body {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 4.5);
    inline-size: 100%;
    max-inline-size: calc(var(--s5) * 39);
    margin-inline: auto;
    padding: var(--s15) var(--s6) var(--s6);
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: var(--s15);
  }
  .body :global(.lost) {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: var(--s15);
    padding: calc(var(--s1) * 5.5);
  }
  .acts {
    display: flex;
    gap: var(--s2);
    margin-block-start: var(--s2);
  }
  .path {
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }
</style>
