<script lang="ts">
  // A settings row: label (and hint) on the left, the control on the right. `id` names the label so
  // the control can point at it with `aria-labelledby`.
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLAttributes<HTMLDivElement>, 'children' | 'class' | 'id'> {
    /** Label and hint, already translated. */
    label?: string;
    hint?: string;
    /** The hint is a path or code, set in the monospace face. */
    hintMono?: boolean;
    id?: string;
    testid?: string;
    /** The control takes the room right of the label; a narrow row wraps it under the label. */
    grow?: boolean;
    /** The card's title row: the label reads as its heading. */
    heading?: boolean;
    /** A row of a short list (28px tall) rather than a settings row. */
    compact?: boolean;
    /** The row stands out on an accent wash, its hint in the override colour (a value set here, not inherited). */
    highlight?: boolean;
    children?: Snippet;
  }

  let {
    label,
    hint,
    hintMono = false,
    id,
    testid,
    grow = false,
    heading = false,
    compact = false,
    highlight = false,
    children,
    ...rest
  }: Props = $props();
</script>

<div class={['frow', grow && 'grow', compact && 'compact', highlight && 'hl']} data-testid={testid} {...rest}>
  <span class="l"
    >{#if heading}<b class="h2" {id}>{label}</b>{:else}<span {id}>{label}</span>{/if}{#if hint}<small class={[hintMono && 'mono']}
        >{hint}</small
      >{/if}</span
  >
  {@render children?.()}
</div>
