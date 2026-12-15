<script lang="ts" generics="I extends MenuItem">
  // An in-content popover list (header suggestions, autocomplete); context menus are native. The
  // owner keeps focus in its input and moves `active`; a click picks an item without taking focus.
  // A `heading` item heads a group; items with `checked` set draw a check mark on the current one.
  import Icon from './Icon.svelte';
  import type { MenuItem } from './menu';

  interface Props {
    items: readonly I[];
    onpick: (item: I) => void;
    /** Index of the highlighted item, `-1` for none. */
    active?: number;
    /** Laid out in the flow instead of floating (design pages, panels). */
    inline?: boolean;
    /** As tall as its host allows (the host's `max-block-size`) instead of the usual menu height. */
    fit?: boolean;
    /** Accessible name of the list, already translated. */
    label?: string;
    testid?: string;
  }

  let { items, onpick, active = -1, inline = false, fit = false, label, testid }: Props = $props();
  const marks = $derived(items.some((item) => item.checked !== undefined));
</script>

<div class={['menu', inline && 'static', fit && 'fit']} role="listbox" aria-label={label} data-testid={testid}>
  {#each items as item, i (item.id)}
    {#if item.heading}
      <div class="mh" id={item.id} role="presentation">{item.label}</div>
    {:else}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class={['mi', item.class, i === active && 'on', item.disabled && 'off']}
        id={item.id}
        data-testid={item.testid}
        role="option"
        aria-selected={i === active}
        aria-disabled={item.disabled}
        aria-current={item.checked || undefined}
        tabindex="-1"
        onmousedown={(e) => e.preventDefault()}
        onclick={() => !item.disabled && onpick(item)}
      >
        {#if marks}<span class="mck" aria-hidden="true">{#if item.checked}<Icon name="check" size={12} />{/if}</span
          >{/if}{item.label}{#if item.hint}<span class="kbd">{item.hint}</span>{/if}
      </div>
    {/if}
  {/each}
</div>
