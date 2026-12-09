<script lang="ts">
  // An alert: a question in the middle of a dimmed window with one button per answer, stacked full
  // width. Modal while open (see `modal.ts`).
  import { onMount } from 'svelte';
  import { t } from '../i18n';
  import Button from './Button.svelte';
  import { holdModal } from './modal';

  interface Action {
    labelKey: string;
    variant: 'normal' | 'default' | 'danger';
    testid?: string;
    /** The safe answer (what Esc does): it starts focused, so Return cannot pick a destructive one. */
    cancel?: boolean;
    run: () => void;
  }

  interface Props {
    titleKey: string;
    /** Detail under the title, already translated. */
    message?: string;
    actions: Action[];
    onclose: () => void;
    testid?: string;
  }

  let { titleKey, message, actions, onclose, testid }: Props = $props();

  const uid = $props.id();
  let layer: HTMLElement;
  let box: HTMLElement;

  onMount(() => {
    const release = holdModal(layer, box, () => onclose());
    box.querySelector<HTMLElement>('[data-cancel]')?.focus();
    return release;
  });
</script>

<div class="dim-win" bind:this={layer}>
  <div
    class="alert"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    aria-describedby={message ? `${uid}-message` : undefined}
    data-testid={testid}
    tabindex="-1"
    bind:this={box}
  >
    <b id="{uid}-title">{t(titleKey)}</b>
    {#if message}<span id="{uid}-message" class="msg">{message}</span>{/if}
    <div class="acts">
      {#each actions as action (action.labelKey)}
        <Button
          variant={action.variant}
          size="lg"
          testid={action.testid}
          data-cancel={action.cancel || undefined}
          onclick={action.run}>{t(action.labelKey)}</Button
        >
      {/each}
    </div>
  </div>
</div>

<style>
  /* Covers the window whatever the alert is mounted in; the alert sits centred in its upper part. */
  .dim-win {
    position: fixed;
    z-index: var(--z-sheet);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: calc(var(--s1) * 35);
  }
  b {
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .msg {
    font-size: var(--fs-small);
    line-height: var(--lh-tight);
    overflow-wrap: anywhere;
  }
  .acts {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    width: 100%;
  }
  .acts :global(.btn) {
    width: 100%;
  }
</style>
