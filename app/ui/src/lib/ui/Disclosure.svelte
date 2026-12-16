<script lang="ts">
  // A native disclosure (`details` / `summary`): the summary line toggles the content under it.
  // `open` follows the user's toggling and can be bound. `plain` drops the tinted box, for a disclosure
  // nested in another one.
  import type { Snippet } from 'svelte';

  interface Props {
    /** Summary line, already translated. */
    summary: string;
    open?: boolean;
    plain?: boolean;
    testid?: string;
    children: Snippet;
  }

  let { summary, open = $bindable(false), plain = false, testid, children }: Props = $props();
</script>

<details class={['disclosure', plain && 'plain']} bind:open data-testid={testid}>
  <summary>{summary}</summary>
  <div class="disclosure-body">{@render children()}</div>
</details>

<style>
  .disclosure {
    border-radius: var(--r-md);
    background: var(--fill-1);
    padding: var(--s2) calc(var(--s1) * 2.5);
  }
  .disclosure.plain {
    border-radius: 0;
    background: none;
    padding: 0;
  }
  summary {
    cursor: default;
    font-size: var(--fs-note);
    font-weight: var(--fw-semibold);
    overflow-wrap: anywhere;
  }
  /* The focus ring itself comes from the global `:focus-visible` rule; only its corners are set here. */
  summary:focus-visible {
    border-radius: var(--r-xs);
  }
  .disclosure-body {
    margin-block-start: var(--s15);
    display: flex;
    flex-direction: column;
    gap: var(--s15);
  }
</style>
