<script lang="ts">
  import { ICONS, type IconName } from './icons';

  interface Props {
    name: IconName;
    size?: number;
    /** Accessible name; without it the icon is decorative and hidden. */
    label?: string;
    /** Drawn on a coloured tile, which takes a slightly heavier stroke. */
    onTile?: boolean;
  }

  let { name, size = 16, label, onTile = false }: Props = $props();

  const Glyph = $derived(ICONS[name]);
  const strokeWidth = $derived(size < 13 ? 2.3 : onTile ? 2 : 1.75);
</script>

{#if label}
  <Glyph {size} {strokeWidth} role="img" aria-label={label} />
{:else}
  <Glyph {size} {strokeWidth} aria-hidden="true" />
{/if}
