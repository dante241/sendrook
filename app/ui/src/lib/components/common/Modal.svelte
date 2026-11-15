<script module lang="ts">
  /** Open modals, innermost last: only the innermost one answers Esc. */
  const stack: symbol[] = [];
</script>

<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { t } from '../../i18n';

  let {
    title,
    onclose,
    testid,
    children,
    footer,
  }: { title: string; onclose: () => void; testid?: string; children: Snippet; footer?: Snippet } = $props();

  const uid = $props.id();
  const me = Symbol('modal');
  let dialog: HTMLElement;

  const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select, textarea, [tabindex]:not([tabindex="-1"])';

  onMount(() => {
    const previous = document.activeElement as HTMLElement | null;
    stack.push(me);
    const focusables = () => Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE));
    (focusables()[0] ?? dialog).focus();

    // Capture phase: the modal answers Esc before the app's shortcuts and keeps Tab inside itself.
    const onKey = (e: KeyboardEvent) => {
      if (stack.at(-1) !== me) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onclose();
      } else if (e.key === 'Tab') {
        const all = focusables();
        if (all.length === 0) return;
        const first = all[0];
        const last = all[all.length - 1];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      stack.splice(stack.indexOf(me), 1);
      previous?.focus?.();
    };
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div
    class="modal"
    role="dialog"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    data-testid={testid}
    tabindex="-1"
    bind:this={dialog}
  >
    <header>
      <h2 id="{uid}-title">{title}</h2>
      <button type="button" class="icon" aria-label={t('app-dialog-close')} title={t('app-dialog-close')} onclick={onclose}>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
      </button>
    </header>
    <div class="content">{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-modal);
    display: grid;
    place-items: center;
    padding: 1.5rem;
    background: var(--backdrop);
    animation: fade 150ms var(--ease-out);
  }
  .modal {
    display: flex;
    flex-direction: column;
    inline-size: min(34rem, 100%);
    max-block-size: min(40rem, 100%);
    background: var(--bg);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
    animation: rise 200ms var(--ease-out);
  }
  .modal:focus {
    outline: none;
  }
  header {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.875rem 1rem 0.5rem 1.25rem;
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
    text-wrap: balance;
  }
  .content {
    overflow: auto;
    padding: 0.25rem 1.25rem 1rem;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.5rem;
    padding: 0.75rem 1.25rem 1rem;
    border-block-start: 1px solid var(--border);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(0.375rem) scale(0.98);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .backdrop,
    .modal {
      animation: none;
    }
  }
</style>
