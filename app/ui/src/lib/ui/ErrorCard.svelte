<script lang="ts">
  // Error cards at the bottom right of the window: what failed as the title when known, the translated
  // error, the stable error code, Details (the engine's message and fields, selectable for a bug
  // report), up to two actions (each closes the card after it runs), and a close button that shows on
  // hover or keyboard focus. At most three; a newer one pushes the oldest out.
  import { SvelteSet } from 'svelte/reactivity';
  import { t, tCode } from '../i18n';
  import { notify, type ErrorAction } from '../stores/notify';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  const errors = notify.errors;
  /** Cards whose details are open. */
  const open = new SvelteSet<number>();

  function toggle(id: number) {
    if (open.has(id)) open.delete(id);
    else open.add(id);
  }

  function close(id: number) {
    open.delete(id);
    notify.dismissError(id);
  }

  function act(id: number, action: ErrorAction) {
    action.run();
    close(id);
  }
</script>

<div class="cards">
  {#each $errors as entry (entry.id)}
    {@const error = entry.error}
    {@const text = tCode(error.code, { message: error.message, ...error.detail })}
    <div class="card" role="alert" data-testid="error-card" data-code={error.code}>
      <span class="ic" aria-hidden="true">!</span>
      <div class="body">
        <b class="heading">{entry.titleKey ? t(entry.titleKey, entry.titleArgs) : text}</b>
        {#if entry.titleKey}<span class="text">{text}</span>{/if}
        <span class="mono ecode" data-testid="error-card-code">{error.code}</span>
        {#if open.has(entry.id)}
          <dl class="details selectable" data-selectable>
            <dd class="message">{error.message}</dd>
            {#each Object.entries(error.detail) as [key, value] (key)}
              <dt>{key}</dt>
              <dd class="mono">{value}</dd>
            {/each}
          </dl>
        {/if}
        <div class="actions">
          <Button testid="error-card-details" aria-expanded={open.has(entry.id)} onclick={() => toggle(entry.id)}>
            {t('notify-details')}
          </Button>
          {#if entry.action}
            {@const action = entry.action}
            <Button testid="error-card-action" onclick={() => act(entry.id, action)}>{t(action.labelKey)}</Button>
          {/if}
          {#if entry.secondary}
            {@const secondary = entry.secondary}
            <Button testid="error-card-secondary" onclick={() => act(entry.id, secondary)}>{t(secondary.labelKey)}</Button>
          {/if}
        </div>
      </div>
      <span class="close">
        <Button variant="icon" size="sm" testid="error-card-close" title={t('notify-dismiss')} onclick={() => close(entry.id)}>
          <Icon name="x" size={12} />
        </Button>
      </span>
    </div>
  {/each}
</div>

<style>
  .cards {
    position: fixed;
    inset-inline-end: var(--s4);
    inset-block-end: calc(var(--h-lg) + var(--s4));
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    inline-size: min(calc(var(--s1) * 90), calc(100vw - var(--s8)));
    pointer-events: none;
  }
  .card {
    pointer-events: auto;
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: calc(var(--s1) * 2.5);
    padding: var(--s3) calc(var(--s1) * 3.5);
    border-radius: var(--r-lg);
    background: var(--toast);
    backdrop-filter: saturate(180%) blur(var(--s5));
    -webkit-backdrop-filter: saturate(180%) blur(var(--s5));
    box-shadow: var(--sh-pop);
    animation: fadeIn var(--normal) var(--ease) both;
  }
  .ic {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    inline-size: calc(var(--s1) * 5.5);
    block-size: calc(var(--s1) * 5.5);
    border-radius: var(--r-pill);
    background: var(--err);
    color: var(--fg-on-accent);
    font-weight: var(--fw-semibold);
  }
  .body {
    flex: 1;
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
    gap: var(--s1);
  }
  .heading,
  .text {
    overflow-wrap: anywhere;
  }
  .text {
    font-size: var(--fs-note);
    line-height: var(--lh-normal);
  }
  .ecode {
    font-size: var(--fs-small);
    color: var(--fg-2);
  }
  .close {
    position: absolute;
    inset-block-start: calc(var(--s1) * 1.5);
    inset-inline-end: calc(var(--s1) * 1.5);
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .card:hover .close,
  .close:focus-within {
    opacity: 1;
  }
  .details {
    margin: 0;
    padding: var(--s2);
    border-radius: var(--r-xs);
    background: var(--fill-1);
    font-size: var(--fs-small);
    overflow-wrap: anywhere;
    max-block-size: calc(var(--s8) * 5);
    overflow-y: auto;
  }
  dt {
    color: var(--fg-2);
  }
  dd {
    margin: 0;
  }
  .message {
    margin-block-end: var(--s1);
  }
  .actions {
    display: flex;
    gap: calc(var(--s1) * 1.5);
    margin-block-start: var(--s1);
  }
</style>
