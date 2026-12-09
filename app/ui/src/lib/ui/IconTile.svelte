<script lang="ts">
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';

  let {
    name,
    color,
    label,
  }: {
    name?: IconName;
    /** Tile colour; blue when omitted. */
    color?: 'gray' | 'green' | 'orange' | 'purple' | 'red' | 'teal';
    /** Accessible name; without it the tile is decorative. */
    label?: string;
  } = $props();
</script>

<span class={['tile', color]}>{#if name}<Icon {name} size={14} {label} onTile />{/if}</span>
