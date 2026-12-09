<script lang="ts">
  // The toolbar over a content area: title (and subtitle) on the left, the actions grouped in a glass
  // capsule on the right. Extra attributes (drag region, test id) go on the bar.
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLAttributes<HTMLElement>, 'title' | 'children'> {
    /** Title and subtitle, already translated. */
    title?: string;
    subtitle?: string;
    /** Accessible name of the action group, already translated. */
    label?: string;
    testid?: string;
    /** The actions, usually `ToolbarButton`s. */
    children?: Snippet;
  }

  let { title, subtitle, label, testid, children, ...rest }: Props = $props();
</script>

<header class="tbar" data-testid={testid} {...rest}>
  {#if title}<span class="title"><b>{title}</b>{#if subtitle}<span>{subtitle}</span>{/if}</span>{/if}
  <span class="sp"></span>
  {#if children}<span class="glass-grp" role="toolbar" aria-label={label}>{@render children()}</span>{/if}
</header>
