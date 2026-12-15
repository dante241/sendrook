<script lang="ts">
  // The window's status bar: the workspace switcher (with its tile colour), the active environment pop-up tinted by
  // its colour with the variables peek button after it, the proxy in use with a state dot, the one-line status message, then the pane
  // orientation and console toggles; the console toggle counts the errors and warnings not seen yet.
  import type { NetworkSettings_Serialize } from '../../bindings';
  import { ariaKeyshortcuts, bindingLabel, effectiveBindings } from '../../shortcuts';
  import { executeCommand } from '../../commands';
  import { currentLang, t } from '../../i18n';
  import { console as consolePanel } from '../../stores/console';
  import { env } from '../../stores/env';
  import { layout } from '../../stores/layout';
  import { settings } from '../../stores/settings';
  import { workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import StatusMessage from '../../ui/StatusMessage.svelte';
  import EnvPeek from '../env/EnvPeek.svelte';
  import { sortedEnvironments } from '../env/sorted';
  import WorkspaceSwitcher from '../workspace/WorkspaceSwitcher.svelte';

  const snapshot = env.snapshot;
  const environments = $derived(sortedEnvironments($snapshot?.environments ?? [], currentLang()));
  const active = $derived(environments.find((e) => e.id === $snapshot?.active) ?? null);
  const envName = $derived(active?.name ?? t('status-env-none'));

  let peekOpen = $state(false);
  let peekHead = $state<HTMLElement>();
  const peekButton = () => peekHead?.querySelector<HTMLButtonElement>('[data-testid="env-peek-button"]') ?? undefined;
  function closePeek(refocus: boolean) {
    peekOpen = false;
    if (refocus) peekButton()?.focus();
  }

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

  /** Dot colour of a proxy mode: off grey, the automatic modes green, a hand-set proxy orange. */
  function proxyDot(mode: NetworkSettings_Serialize['proxy_mode'] | undefined): 'gray' | 'green' | 'amber' {
    if (mode === 'off') return 'gray';
    return mode === 'manual' ? 'amber' : 'green';
  }

  const proxy = $derived(proxyLabel($settings?.network));
  const proxyColor = $derived(proxyDot($settings?.network?.proxy_mode));
  const envColor = $derived(active?.color ?? 'gray');
  /** The badge shows the unseen errors; with none, the unseen warnings; with neither, nothing. */
  const badge = $derived.by(() => {
    const { errors, warnings } = $consolePanel.unseen;
    if (errors > 0) return { level: 'err', count: errors, label: t('status-console-unseen-errors', { count: errors }) } as const;
    if (warnings > 0) return { level: 'warn', count: warnings, label: t('status-console-unseen-warnings', { count: warnings }) } as const;
    return null;
  });
  const name = $derived($workspace.tree?.name ?? t('status-workspace-none'));
  const side = $derived($layout.orientation === 'Vertical');
  const stackBinding = $derived(effectiveBindings($settings?.shortcuts ?? {}).get('toggle-orientation')?.[0]);
  const stackLabel = $derived(t(side ? 'status-stack-side' : 'status-stack-stacked'));
</script>

<footer class="bar bot status" data-testid="status-bar">
  <span class="workspace" data-testid="status-workspace">
    {#if $workspace.tree}<WorkspaceSwitcher />{:else}<span class="cell">{name}</span>{/if}
  </span>
  <span aria-hidden="true">·</span>
  <span
    class={['pop', 'plain', 'env', `tint-${envColor}`, envColor === 'red' && 'prod']}
    data-testid="status-env"
    data-env-color={active?.color ?? undefined}
    title={envName}
  >
    <span class={['dotc', `env-${envColor}`]} aria-hidden="true"></span>
    <span class="face" aria-hidden="true">{envName}</span>
    <span class="chev" aria-hidden="true"><Icon name="chevrons-up-down" size={10} /></span>
    <select aria-label={t('env-select-label')} value={active?.id ?? ''} disabled={!$snapshot} onchange={chooseEnv}>
      <option value="">{t('status-env-none')}</option>
      {#each environments as e (e.id)}
        <option value={e.id}>{e.name}</option>
      {/each}
    </select>
  </span>
  <span class="peek-head" data-testid="status-env-peek" bind:this={peekHead}>
    <Button
      variant="icon"
      size="sm"
      testid="env-peek-button"
      title={t('env-peek-show')}
      aria-haspopup="dialog"
      aria-expanded={peekOpen}
      disabled={!$snapshot}
      onclick={() => (peekOpen ? closePeek(false) : (peekOpen = true))}><Icon name="eye" size={13} /></Button
    >
    {#if peekOpen}<EnvPeek anchor={peekButton()} onclose={closePeek} />{/if}
  </span>
  <span aria-hidden="true">·</span>
  <span class="proxy" data-testid="status-proxy" data-proxy-color={proxyColor} title={$settings?.network?.proxy_url ?? proxy}>
    <span class={['dotc', `env-${proxyColor}`]} data-testid="status-proxy-dot" aria-hidden="true"></span>
    <span class="cell">{proxy}</span>
  </span>
  <StatusMessage />
  <span class="sp"></span>
  <Button
    variant="plain"
    size="sm"
    testid="status-stack"
    data-keys={stackBinding ? bindingLabel(stackBinding) : undefined}
    aria-keyshortcuts={stackBinding ? ariaKeyshortcuts(stackBinding) : undefined}
    title={stackBinding ? `${stackLabel} ${bindingLabel(stackBinding)}` : stackLabel}
    onclick={() => void executeCommand('toggle-orientation')}>{stackLabel}</Button
  >
  <!-- aria-expanded lets aria-controls name the panel while it is closed (not in the DOM). -->
  <Button
    variant="plain"
    size="sm"
    testid="console-toggle"
    aria-controls="console-panel"
    aria-pressed={$consolePanel.open}
    aria-expanded={$consolePanel.open}
    onclick={() => void executeCommand('toggle-console')}
    >{t('app-console-toggle')}{#if badge}<span class="tag {badge.level}" data-testid="console-badge" data-level={badge.level} aria-hidden="true"
        >{badge.count}</span
      ><span class="sr">{badge.label}</span>{/if}</Button
  >
</footer>

<style>
  .status {
    position: relative;
    gap: var(--s3);
    padding-inline: var(--s3);
  }
  .cell {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .workspace,
  .proxy {
    display: flex;
    align-items: center;
    gap: var(--s15);
    min-inline-size: 0;
  }
  .workspace {
    max-inline-size: 40%;
  }
  .env {
    min-inline-size: 0;
    max-inline-size: calc(var(--s8) * 6);
  }
  .peek-head {
    position: relative;
    display: flex;
    align-items: center;
    flex: none;
  }
  .face {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sp {
    flex: 1;
  }
</style>
