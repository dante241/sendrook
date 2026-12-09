<script lang="ts">
  // The window's status bar: workspace, the active environment pop-up (with its colour), the proxy in
  // use, the one-line status message, then the pane orientation and console toggles.
  import type { NetworkSettings_Serialize } from '../../bindings';
  import { ariaKeyshortcuts, bindingLabel, effectiveBindings } from '../../shortcuts';
  import { executeCommand } from '../../commands';
  import { currentLang, t } from '../../i18n';
  import { console as consolePanel } from '../../stores/console';
  import { env } from '../../stores/env';
  import { layout } from '../../stores/layout';
  import { settings } from '../../stores/settings';
  import { workspace } from '../../stores/workspace';
  import Icon from '../../ui/Icon.svelte';
  import StatusMessage from '../../ui/StatusMessage.svelte';
  import { sortedEnvironments } from '../env/sorted';

  const snapshot = env.snapshot;
  const environments = $derived(sortedEnvironments($snapshot?.environments ?? [], currentLang()));
  const active = $derived(environments.find((e) => e.id === $snapshot?.active) ?? null);
  const envName = $derived(active?.name ?? t('status-env-none'));

  async function chooseEnv(e: Event & { currentTarget: HTMLSelectElement }) {
    const select = e.currentTarget;
    await env.select(select.value || null);
    // A failed switch leaves the shown choice on the real active environment.
    select.value = $snapshot?.active ?? '';
  }

  /** `host:port` of a manual proxy URL, without `user@`; `null` when there is none. */
  function proxyHost(url: string | null | undefined): string | null {
    const raw = url?.trim();
    if (!raw) return null;
    try {
      const host = new URL(raw).host;
      if (host) return host;
    } catch {
      // Not a URL (no scheme): strip the parts by hand below.
    }
    return raw.replace(/^[a-z][\w+.-]*:\/\//i, '').replace(/^[^@/]*@/, '').split('/')[0] || null;
  }

  function proxyLabel(network: Partial<NetworkSettings_Serialize> | undefined): string {
    switch (network?.proxy_mode ?? 'system') {
      case 'off':
        return t('status-proxy-off');
      case 'pac':
        return t('status-proxy-pac');
      case 'env':
        return t('status-proxy-env');
      case 'manual': {
        const host = proxyHost(network?.proxy_url);
        return host ? t('status-proxy-host', { host }) : t('status-proxy-manual');
      }
      default:
        return t('status-proxy-system');
    }
  }

  const proxy = $derived(proxyLabel($settings?.network));
  const name = $derived($workspace.tree?.name ?? t('status-workspace-none'));
  const side = $derived($layout.orientation === 'Vertical');
  const stackBinding = $derived(effectiveBindings($settings?.shortcuts ?? {}).get('toggle-orientation')?.[0]);
  const stackLabel = $derived(t(side ? 'status-stack-side' : 'status-stack-stacked'));
</script>

<footer class="bar bot status" data-testid="status-bar">
  <span class="cell workspace" data-testid="status-workspace" title={$workspace.tree?.root ?? name}>{name}</span>
  <span
    class={['pop', 'plain', 'env', active?.color === 'red' && 'prod']}
    data-testid="status-env"
    data-env-color={active?.color ?? undefined}
    title={envName}
  >
    <span class={['dotc', `env-${active?.color ?? 'gray'}`]} aria-hidden="true"></span>
    <span class="face" aria-hidden="true">{envName}</span>
    <span class="chev" aria-hidden="true"><Icon name="chevron-down" size={10} /></span>
    <select aria-label={t('env-select-label')} value={active?.id ?? ''} disabled={!$snapshot} onchange={chooseEnv}>
      <option value="">{t('status-env-none')}</option>
      {#each environments as e (e.id)}
        <option value={e.id}>{e.name}</option>
      {/each}
    </select>
  </span>
  <span class="cell" data-testid="status-proxy" title={$settings?.network?.proxy_url ?? proxy}>{proxy}</span>
  <StatusMessage />
  <span class="sp"></span>
  <button
    type="button"
    class="btn plain sm"
    data-testid="status-stack"
    aria-keyshortcuts={stackBinding ? ariaKeyshortcuts(stackBinding) : undefined}
    title={stackBinding ? `${stackLabel} ${bindingLabel(stackBinding)}` : stackLabel}
    onclick={() => void executeCommand('toggle-orientation')}>{stackLabel}</button
  >
  <!-- aria-expanded lets aria-controls name the panel while it is closed (not in the DOM). -->
  <button
    type="button"
    class="btn plain sm console-toggle"
    data-testid="console-toggle"
    aria-controls="console-panel"
    aria-pressed={$consolePanel.open}
    aria-expanded={$consolePanel.open}
    onclick={() => void executeCommand('toggle-console')}>{t('app-console-toggle')}</button
  >
</footer>

<style>
  .status {
    position: relative;
    gap: var(--s2);
    padding-inline: var(--s3) var(--s2);
  }
  .cell {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .workspace {
    color: var(--fg);
    font-weight: var(--fw-medium);
    max-inline-size: 40%;
  }
  .env {
    min-inline-size: 0;
    max-inline-size: calc(var(--s8) * 6);
  }
  .face {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sp {
    flex: 1;
  }
  .status .btn {
    flex: none;
    white-space: nowrap;
    color: var(--fg-2);
  }
  .status .console-toggle[aria-pressed='true'] {
    color: var(--fg);
  }
</style>
