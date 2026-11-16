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
  let backdrop: HTMLElement;
  let dialog: HTMLElement;
  let closeButton: HTMLButtonElement;

  const FOCUSABLE = 'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])';

  /** Controls Tab can reach inside `root`: not disabled, not under `hidden` or `inert`. */
  const reachable = (root: Element) =>
    Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
      (el) => !el.matches(':disabled') && !el.closest('[hidden], [inert]'),
    );

  /** Makes every sibling of the modal and of each of its ancestors inert; returns the undo. */
  function inertOutside(root: HTMLElement): () => void {
    const changed: HTMLElement[] = [];
    for (let node: HTMLElement | null = root; node && node !== document.body; node = node.parentElement) {
      for (const sibling of node.parentElement?.children ?? []) {
        if (sibling === node || !(sibling instanceof HTMLElement) || sibling.hasAttribute('inert')) continue;
        sibling.setAttribute('inert', '');
        changed.push(sibling);
      }
    }
    return () => changed.forEach((el) => el.removeAttribute('inert'));
  }

  onMount(() => {
    const previous = document.activeElement as HTMLElement | null;
    stack.push(me);
    const restore = inertOutside(backdrop);
    // Start on the content (or the footer's first action), never on the close x in the header.
    (reachable(dialog).find((el) => el !== closeButton) ?? dialog).focus();

    // Capture phase: the modal answers Esc before the app's shortcuts and keeps Tab inside itself.
    const onKey = (e: KeyboardEvent) => {
      if (stack.at(-1) !== me) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onclose();
      } else if (e.key === 'Tab') {
        const all = reachable(dialog);
        if (all.length === 0) return;
        const first = all[0];
        const last = all[all.length - 1];
        // Focus on the dialog itself or (somehow) outside it: Tab re-enters at the edges.
        const at = document.activeElement;
        const inside = at !== dialog && dialog.contains(at);
        if (e.shiftKey && (!inside || document.activeElement === first)) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && (!inside || document.activeElement === last)) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      stack.splice(stack.indexOf(me), 1);
      restore();
      // The opener may be gone (its row was deleted): fall back into the app chrome.
      if (previous?.isConnected && !previous.closest('[inert]')) previous.focus();
      else {
        const chrome = document.querySelector<HTMLElement>('[data-testid="app-chrome"]');
        if (chrome) (reachable(chrome).find((el) => !backdrop.contains(el)) ?? chrome).focus();
      }
    };
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" bind:this={backdrop} onclick={(e) => e.target === e.currentTarget && onclose()}>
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
      <button
        type="button"
        class="icon"
        aria-label={t('app-dialog-close')}
        title={t('app-dialog-close')}
        onclick={onclose}
        bind:this={closeButton}
      >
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
    padding: var(--space-7);
    background: var(--color-backdrop);
    animation: fade var(--duration-fast) var(--ease-out);
  }
  .modal {
    display: flex;
    flex-direction: column;
    inline-size: min(calc(var(--space-8) * 17), 100%);
    /* Never taller than the viewport minus the backdrop's margin; the content scrolls instead. */
    max-block-size: min(calc(var(--space-8) * 20), calc(100dvh - var(--space-7) * 2));
    background: var(--color-bg);
    color: var(--color-text);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-modal);
    animation: rise var(--duration-normal) var(--ease-out);
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-5);
    padding: var(--space-5) var(--space-4) var(--space-4) var(--space-6);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--font-size-large);
    font-weight: var(--font-weight-semibold);
    text-wrap: balance;
  }
  .content {
    min-block-size: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-block-start: var(--space-2);
    padding-inline: var(--space-6);
    padding-block-end: var(--space-6);
  }
  footer {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--space-4);
    padding: var(--space-5) var(--space-6) var(--space-6);
    border-block-start: 1px solid var(--color-border);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(var(--space-3)) scale(0.98);
    }
  }
</style>
