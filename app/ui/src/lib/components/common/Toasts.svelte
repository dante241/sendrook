<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity';
  import { t, tCode } from '../../i18n';
  import { toasts } from '../../stores/toasts';

  /** Error toasts whose details are expanded. */
  const expanded = new SvelteSet<number>();

  function toggle(id: number) {
    if (expanded.has(id)) expanded.delete(id);
    else expanded.add(id);
  }
</script>

<!-- One polite live region: each keyed toast is inserted once, so each is announced once. -->
<section class="toasts" role="status" aria-live="polite" data-testid="toast-stack">
  {#each $toasts as toast (toast.id)}
    {#if toast.kind === 'error'}
      <!-- Expanded details are data the user copies into a bug report: selectable like other data. -->
      <div
        class="toast error"
        data-testid="toast"
        data-code={toast.error.code}
        data-selectable={expanded.has(toast.id) ? '' : undefined}
      >
        <p>{tCode(toast.error.code, { message: toast.error.message, ...toast.error.detail })}</p>
        <div class="actions">
          <code class="code">{toast.error.code}</code>
          <button
            type="button"
            class="subtle"
            data-testid="toast-details"
            aria-expanded={expanded.has(toast.id)}
            onclick={() => toggle(toast.id)}
          >
            {t('app-toast-details')}
          </button>
          {@render dismiss(toast.id)}
        </div>
        {#if expanded.has(toast.id)}
          <dl>
            <dt>{t('app-toast-code')}</dt>
            <dd><code>{toast.error.code}</code></dd>
            <dd class="message">{toast.error.message}</dd>
            {#each Object.entries(toast.error.detail) as [key, value] (key)}
              <dt>{key}</dt>
              <dd><code>{value}</code></dd>
            {/each}
          </dl>
        {/if}
      </div>
    {:else}
      <div class="toast" data-testid="toast">
        <p>{t(toast.key, toast.args)}</p>
        {#if toast.warnings.length > 0}
          <!-- Long lists scroll inside the toast; focusable so the keyboard can scroll it too. -->
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <ul class="warnings" tabindex="0">
            {#each toast.warnings as w, i (i)}
              <li data-code={w.code}>{tCode(w.code, w.args)}</li>
            {/each}
          </ul>
        {/if}
        <div class="actions">
          {#if toast.action}
            {@const action = toast.action}
            <button
              type="button"
              class="subtle"
              data-testid={action.testid}
              onclick={() => {
                action.run();
                toasts.dismiss(toast.id);
              }}
            >
              {t(action.label)}
            </button>
          {/if}
          {@render dismiss(toast.id)}
        </div>
      </div>
    {/if}
  {/each}
</section>

{#snippet dismiss(id: number)}
  <button
    type="button"
    class="icon"
    aria-label={t('app-toast-dismiss')}
    title={t('app-toast-dismiss')}
    onclick={() => {
      expanded.delete(id);
      toasts.dismiss(id);
    }}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
  </button>
{/snippet}

<style>
  .toasts {
    position: fixed;
    inset-block-end: calc(var(--space-8) + var(--space-4));
    inset-inline-end: var(--space-6);
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    inline-size: min(calc(var(--space-8) * 12), calc(100vw - var(--space-8)));
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    padding: var(--space-4) var(--space-4) var(--space-4) var(--space-5);
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-popover);
    animation: enter var(--duration-normal) var(--ease-out);
  }
  p {
    margin: 0 0 var(--space-2);
    overflow-wrap: anywhere;
  }
  .warnings {
    max-block-size: calc(var(--space-8) * 5);
    overflow-y: auto;
    margin: 0 0 var(--space-2);
    padding-inline-start: var(--space-5);
    color: var(--color-text-muted);
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: var(--space-2);
  }
  dl {
    margin: var(--space-3) 0 0;
    padding: var(--space-4) var(--space-4);
    background: var(--color-surface-2);
    border-radius: var(--radius-sm);
  }
  dt {
    color: var(--color-text-muted);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  code {
    font-family: var(--editor-font);
  }
  .code {
    margin-inline-end: auto;
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
  }
  .error .code {
    color: var(--color-danger);
  }
  .message {
    margin-block-start: var(--space-2);
    color: var(--color-text-muted);
  }
  @keyframes enter {
    from {
      opacity: 0;
      transform: translateY(var(--space-4));
    }
  }
</style>
