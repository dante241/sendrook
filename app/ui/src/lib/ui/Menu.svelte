<script lang="ts" generics="I extends MenuItem">
  // An in-content popover list (header suggestions, autocomplete); context menus are native. The
  // owner keeps focus in its input and moves `active`; a click picks an item without taking focus.
  import Icon from './Icon.svelte';
  import type { MenuItem } from './menu';

  interface Props {
    items: readonly I[];
    onpick: (item: I) => void;
    /** Index of the highlighted item, `-1` for none. */
    active?: number;
    /** Laid out in the flow instead of floating (design pages, panels). */
    inline?: boolean;
    /** Accessible name of the list, already translated. */
    label?: string;
    testid?: string;
  }

  let { items, onpick, active = -1, inline = false, label, testid }: Props = $props();
</script>

<div class={['menu', inline && 'static']} role="listbox" aria-label={label} data-testid={testid}>
  {#each items as item, i (item.id)}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class={['mi', item.class, i === active && 'on', item.disabled && 'off']}
      id={item.id}
      data-testid={item.testid}
      role="option"
      aria-selected={i === active}
      aria-disabled={item.disabled}
      tabindex="-1"
      onmousedown={(e) => e.preventDefault()}
      onclick={() => !item.disabled && onpick(item)}
    >
      {#if item.checked !== undefined}<span class="mck" aria-hidden="true"
          >{#if item.checked}<Icon name="check" size={12} />{/if}</span
        >{/if}{item.label}{#if item.hint}<span class="kbd">{item.hint}</span>{/if}
    </div>
  {/each}
</div>
