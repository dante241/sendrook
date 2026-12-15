<script lang="ts" generics="T extends string">
  import type { HTMLSelectAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';

  interface Props extends Omit<HTMLSelectAttributes, 'class' | 'value' | 'onchange' | 'size'> {
    value: T;
    /** A disabled option stays listed but cannot be picked; `class` styles its menu item (e.g. a method colour). */
    options: readonly { value: T; label: string; disabled?: boolean; class?: string; testid?: string }[];
    /** Borderless form for toolbars. */
    plain?: boolean;
    size?: 'sm' | 'md' | 'lg';
    /** A short solid tag before the value (e.g. the A / B of a comparison); `post` uses the POST method colour. */
    tag?: { label: string; tone: 'accent' | 'post' };
    /** An icon before the value. */
    icon?: IconName;
    /** Secondary text after the value, drawn dimmer (e.g. the ↑1 ↓2 of a branch). */
    caption?: string;
    testid?: string;
    onchange?: (value: T) => void;
  }

  let { value = $bindable(), options, plain = false, size = 'md', tag, icon, caption, testid, onchange, ...rest }: Props = $props();

  const current = $derived(options.find((o) => o.value === value)?.label ?? '');
</script>

<!-- The pop-up button face; the transparent native select on top takes clicks, keys and the screen reader. -->
<span class={['pop', plain && 'plain', size === 'sm' && 'sm', size === 'lg' && 'lg']}>
  {#if tag}<span class={['tag', 'lead', tag.tone]} aria-hidden="true">{tag.label}</span>{/if}
  {#if icon}<span class="lead-icon" aria-hidden="true"><Icon name={icon} size={14} /></span>{/if}
  <span class="face" aria-hidden="true">{current}</span>
  {#if caption}<span class="caption" aria-hidden="true">{caption}</span>{/if}
  <span class="chev" aria-hidden="true"><Icon name="chevrons-up-down" size={10} /></span>
  <select {...rest} bind:value data-testid={testid} onchange={() => onchange?.(value)}>
    {#each options as o (o.value)}
      <option value={o.value} disabled={o.disabled} class={o.class} data-testid={o.testid}>{o.label}</option>
    {/each}
  </select>
</span>

<style>
  .face {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .lead-icon {
    flex: none;
    display: flex;
    color: var(--fg-2);
  }
  /* Secondary text in --fg-2: 4.5:1 on the control face and on the toolbar in both themes. */
  .caption {
    flex: none;
    color: var(--fg-2);
    font-variant-numeric: tabular-nums;
  }
  /* Solid like the mockup's A / B markers; text colours keep 4.5:1 on both fills in both themes. */
  .tag.lead {
    flex: none;
  }
  .tag.lead.accent {
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .tag.lead.post {
    background: var(--m-post);
    color: var(--bg);
  }
</style>
