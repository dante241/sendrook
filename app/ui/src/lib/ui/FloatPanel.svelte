<script lang="ts">
  // A floating panel over the window content (`.float-panel`): a header bar, a scrolling body and an
  // optional footer; `extra` sits under the footer for content of its own (a card of settings rows).
  // The body styles chat bubbles: `.bubble.user` (the user's words, accent) and `.bubble.reply`.
  // Position, surface and the flex-column layout come from the global `.float-panel` rule in
  // `lib/styles/components.css`; this component adds only the scoped header, body, footer and bubble styles.
  import type { Snippet } from 'svelte';

  interface Props {
    /** Accessible name of the panel, already translated. */
    label: string;
    testid?: string;
    header: Snippet;
    children: Snippet;
    footer?: Snippet;
    extra?: Snippet;
  }

  let { label, testid, header, children, footer, extra }: Props = $props();
</script>

<aside class="float-panel" aria-label={label} data-testid={testid}>
  <header class="bar">{@render header()}</header>
  <div class="body">{@render children()}</div>
  {#if footer}<footer class="foot">{@render footer()}</footer>{/if}
  {#if extra}{@render extra()}{/if}
</aside>

<style>
  .bar {
    height: calc(var(--s1) * 10);
    font-size: var(--fs-chrome);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: var(--s3);
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 2.5);
  }
  .foot {
    flex: none;
    padding: calc(var(--s1) * 2.5) var(--s3);
    border-top: var(--hairline) solid var(--sep);
    display: flex;
    flex-direction: column;
    gap: var(--s2);
  }
  .body :global(.bubble) {
    max-width: 92%;
    line-height: var(--lh-normal);
    overflow-wrap: anywhere;
  }
  .body :global(.bubble.user) {
    align-self: flex-end;
    max-width: 85%;
    padding: var(--s2) calc(var(--s1) * 2.75);
    line-height: var(--lh-chat);
    border-radius: var(--r-xl);
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .body :global(.bubble.reply) {
    align-self: flex-start;
    line-height: var(--lh-relaxed);
    display: flex;
    flex-direction: column;
    gap: var(--s2);
  }
</style>
