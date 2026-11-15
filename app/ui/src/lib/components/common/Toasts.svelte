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

<section class="toasts" aria-live="polite">
  {#each $toasts as toast (toast.id)}
    {#if toast.kind === 'error'}
      <div class="toast error" role="alert" data-testid="toast" data-code={toast.error.code}>
        <p>{tCode(toast.error.code, { message: toast.error.message, ...toast.error.detail })}</p>
        <div class="actions">
          <code class="code">{toast.error.code}</code>
          <button
            type="button"
            class="link"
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
      <div class="toast" role="status" data-testid="toast">
        <p>{t(toast.key, toast.args)}</p>
        <div class="actions">
          {#if toast.action}
            {@const action = toast.action}
            <button
              type="button"
              class="link"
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
    inset-block-end: 2.5rem;
    inset-inline-end: 1rem;
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    inline-size: min(24rem, calc(100vw - 2rem));
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    padding: 0.625rem 0.5rem 0.5rem 0.875rem;
    background: var(--bg);
    border: 1px solid var(--border);
    border-inline-start: 3px solid var(--accent);
    border-radius: var(--radius);
    box-shadow: var(--shadow-lg);
    animation: enter 200ms var(--ease-out);
  }
  .toast.error {
    border-inline-start-color: var(--danger);
  }
  p {
    margin: 0 0 0.25rem;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 0.25rem;
  }
  dl {
    margin: 0.375rem 0 0;
    padding: 0.5rem 0.625rem;
    background: var(--surface-2);
    border-radius: var(--radius-sm);
    font-size: 0.8125rem;
  }
  dt {
    color: var(--text-muted);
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
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .message {
    margin-block-start: 0.25rem;
    color: var(--text-muted);
  }
  @keyframes enter {
    from {
      opacity: 0;
      transform: translateY(0.5rem);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .toast {
      animation: none;
    }
  }
</style>
