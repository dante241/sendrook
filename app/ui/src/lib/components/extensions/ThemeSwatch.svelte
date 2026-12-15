<script lang="ts">
  // A theme drawn small, 120×74: its sidebar colour as a strip on the left beside its window colour.
  // A colour the theme leaves out is drawn with the app's own token.
  import type { ThemeSwatch } from '../../bindings';

  let { swatch }: { swatch: ThemeSwatch } = $props();
</script>

<span class="swatch" aria-hidden="true" style:--swatch-side={swatch.side ?? undefined} style:--swatch-main={swatch.main ?? undefined}>
  <span class="strip"></span>
</span>

<style>
  .swatch {
    display: flex;
    inline-size: calc(var(--s1) * 30);
    block-size: calc(var(--s1) * 18.5);
    border-radius: var(--r-md);
    overflow: hidden;
    background: var(--swatch-main, var(--bg));
    box-shadow: inset 0 0 0 var(--hairline) var(--sep);
  }
  .strip {
    inline-size: 33%;
    background: var(--swatch-side, var(--bg-sidebar));
  }
</style>
