<script lang="ts">
  // The one-line status message of the status bar: what just happened, with Undo (Mod+Z) and a
  // "N warnings" button when the action left warnings. A newer message replaces it.
  import { t } from '../i18n';
  import { notify } from '../stores/notify';
  import Icon from './Icon.svelte';
  import WarningsSheet from './WarningsSheet.svelte';

  const current = notify.current;
  /** Id of the message whose warnings sheet is open. */
  let sheetFor = $state<number | null>(null);

  function undo() {
    notify.undoLatest();
  }
</script>

<!-- Hovering or focusing the message keeps it until the pointer or focus leaves. -->
{#if $current}
  {@const entry = $current}
  <div
    class="toast statusmsg"
    role="status"
    aria-live="polite"
    data-testid="status-message"
    onmouseenter={() => notify.hold(true)}
    onmouseleave={() => notify.hold(false)}
    onfocusin={() => notify.hold(true)}
    onfocusout={() => notify.hold(false)}
  >
    <span class="ic" class:ok={entry.tone === 'ok'} aria-hidden="true">
      <Icon name={entry.icon ?? (entry.warnings.length > 0 ? 'triangle-alert' : 'undo-2')} size={10} onTile />
    </span>
    <span class="text">{t(entry.key, entry.args)}</span>
    {#if entry.warnings.length > 0}
      <button type="button" class="btn" data-testid="status-message-warnings" onclick={() => (sheetFor = entry.id)}>
        {t('notify-warnings', { count: entry.warnings.length })}
      </button>
    {/if}
    {#if entry.undo}
      <button type="button" class="btn" data-testid="status-message-undo" onclick={undo}>
        {t('notify-undo')}
      </button>
    {/if}
    {#if entry.warnings.length > 0}
      <!-- A message with warnings does not hide on its own: it can always be dismissed. -->
      <button
        type="button"
        class="btn icon"
        aria-label={t('notify-dismiss')}
        title={t('notify-dismiss')}
        onclick={() => notify.hideStatus(entry.id)}
      >
        <Icon name="x" size={10} />
      </button>
    {/if}
  </div>
{/if}
{#if $current && sheetFor === $current.id}
  <WarningsSheet warnings={$current.warnings} onclose={() => (sheetFor = null)} />
{/if}

<style>
  .statusmsg {
    pointer-events: auto;
    color: var(--fg);
  }
  .ic {
    background: var(--fg-2);
  }
  .ic.ok {
    background: var(--ok);
  }
  .text {
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
