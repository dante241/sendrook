<script lang="ts">
  import { t } from '../../i18n';
  import { settings } from '../../stores/settings';
  import { workspace } from '../../stores/workspace';

  let { onsettings }: { onsettings: () => void } = $props();

  /** Host (and port) of the default proxy; the raw value when it is not a URL. */
  function host(proxy: string): string {
    try {
      return new URL(proxy).host || proxy;
    } catch {
      return proxy;
    }
  }

  const proxy = $derived($settings?.defaults.proxy ? host($settings.defaults.proxy) : null);
  const name = $derived($workspace.tree?.name ?? t('status-workspace-none'));
</script>

<footer class="status">
  <span class="cell workspace" data-testid="status-workspace" title={$workspace.tree?.root ?? name}>{name}</span>
  <span class="cell" data-testid="status-env">{t('status-env-none')}</span>
  {#if proxy}
    <span class="cell" data-testid="status-proxy" title={$settings?.defaults.proxy}>{t('status-proxy', { host: proxy })}</span>
  {/if}
  <span class="grow"></span>
  <button type="button" class="icon" aria-label={t('status-settings')} title={t('status-settings')} onclick={onsettings}>
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="8" cy="8" r="2.25" />
      <path
        d="M8 1.75v1.5M8 12.75v1.5M14.25 8h-1.5M3.25 8h-1.5M12.42 3.58l-1.06 1.06M4.64 11.36l-1.06 1.06M12.42 12.42l-1.06-1.06M4.64 4.64 3.58 3.58"
      />
    </svg>
  </button>
</footer>

<style>
  .status {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    min-block-size: 1.75rem;
    padding-inline: 0.5rem 0.25rem;
    background: var(--surface);
    border-block-start: 1px solid var(--border);
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .cell {
    padding-inline: 0.5rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cell + .cell {
    border-inline-start: 1px solid var(--border);
  }
  .workspace {
    color: var(--text);
    font-weight: 500;
    max-inline-size: 40%;
  }
  .grow {
    flex: 1;
  }
  .icon {
    block-size: 1.5rem;
    inline-size: 1.5rem;
  }
</style>
