<script lang="ts">
  // An alert: a question in the middle of a dimmed window with one button per answer, stacked full
  // width, or a short centred panel whose content comes from `children`. Modal while open (see `modal.ts`).
  import { onMount, type Snippet } from 'svelte';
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
    /** Title already translated, in place of `titleKey`'s. */
    title?: string;
    /** Detail under the title, already translated. */
    message?: string;
    /** Answer buttons, stacked full width under the content; none leaves the panel to `children`. */
    actions?: Action[];
    /** Content between the detail and the buttons. */
    children?: Snippet;
    /** Drawn above the title (an informing panel's icon). */
    icon?: Snippet;
    /** A wider panel, for content such as a short list beside the question. */
    wide?: boolean;
    /** `dialog` for a panel that informs rather than asks. */
    role?: 'alertdialog' | 'dialog';
    /** Keys pressed anywhere inside the panel (after the modal's own Esc and Tab handling). */
    onkeydown?: (e: KeyboardEvent) => void;
    onclose: () => void;
    testid?: string;
    /** Test id of the title. */
    titleTestid?: string;
  }

  let {
    titleKey,
    title,
    message,
    actions = [],
    children,
    icon,
    wide = false,
    role = 'alertdialog',
    onkeydown,
    onclose,
    testid,
    titleTestid,
  }: Props = $props();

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
    class={['alert', wide && 'wide']}
    {role}
    aria-modal="true"
    aria-labelledby="{uid}-title"
    aria-describedby={message ? `${uid}-message` : undefined}
    data-testid={testid}
    tabindex="-1"
    {onkeydown}
    bind:this={box}
  >
    {@render icon?.()}
    <h2 id="{uid}-title" class="ttl" data-testid={titleTestid}>{title ?? t(titleKey)}</h2>
    {#if message}<span id="{uid}-message" class="msg">{message}</span>{/if}
    {@render children?.()}
    {#if actions.length > 0}
      <div class={['acts', children && 'after-content']}>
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
    {/if}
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
  .ttl {
    margin: 0;
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  /* A question's title that takes two lines keeps them close, as the mockups' alerts draw them (13 px at 1.3). */
  .alert[role='alertdialog'] .ttl {
    line-height: var(--lh-title2);
  }
  /* A panel that informs (role=dialog) sits higher, is wider and its title reads as a greeting. */
  .dim-win:has(> [role='dialog']) {
    padding-top: calc(var(--s1) * 30);
  }
  .alert[role='dialog'] {
    width: calc(var(--s1) * 110);
    max-width: calc(100% - var(--s8));
    padding: calc(var(--s1) * 7.5) var(--s8) var(--s6);
    gap: var(--s3);
  }
  .alert[role='dialog'] .ttl {
    margin-block-start: var(--s1);
    font-size: var(--fs-title1);
    font-weight: var(--fw-bold);
    letter-spacing: var(--ls-display);
  }
  .alert.wide {
    width: calc(var(--s1) * 80);
  }
  .msg {
    font-size: var(--fs-small);
    line-height: var(--lh-relaxed);
    overflow-wrap: anywhere;
  }
  .acts {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    width: 100%;
  }
  /* Buttons under content (a list, a card) stand a little apart from it. */
  .acts.after-content {
    margin-top: var(--s1);
  }
  .acts :global(.btn) {
    width: 100%;
  }
</style>
