<script lang="ts" generics="T extends string">
  import type { HTMLSelectAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  interface Props extends Omit<HTMLSelectAttributes, 'class' | 'value' | 'onchange' | 'size'> {
    value: T;
    /** A disabled option stays listed but cannot be picked; `class` styles its menu item (e.g. a method colour). */
    options: readonly { value: T; label: string; disabled?: boolean; class?: string }[];
    /** Borderless form for toolbars. */
    plain?: boolean;
    size?: 'sm' | 'md' | 'lg';
    testid?: string;
    onchange?: (value: T) => void;
  }

  let { value = $bindable(), options, plain = false, size = 'md', testid, onchange, ...rest }: Props = $props();

  const current = $derived(options.find((o) => o.value === value)?.label ?? '');
</script>

<!-- The pop-up button face; the transparent native select on top takes clicks, keys and the screen reader. -->
<span class={['pop', plain && 'plain', size === 'sm' && 'sm', size === 'lg' && 'lg']}>
  <span class="face" aria-hidden="true">{current}</span>
  <span class="chev" aria-hidden="true"><Icon name="chevrons-up-down" size={10} /></span>
  <select {...rest} bind:value data-testid={testid} onchange={() => onchange?.(value)}>
    {#each options as o (o.value)}
      <option value={o.value} disabled={o.disabled} class={o.class}>{o.label}</option>
    {/each}
  </select>
</span>

<style>
  .face {
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
