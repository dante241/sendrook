<script lang="ts">
  // The Sendrook app icon: the paper plane on its dark tile; 92 px, or 72 px when `small`.
  let { small = false }: { small?: boolean } = $props();
</script>

<span class={['app-icon', small && 'small']} aria-hidden="true">
  <svg viewBox="0 0 24 24" fill="none">
    <path class="wing" d="M3.5 12l16-7.5-5.5 16-2.8-6.2z"></path>
    <path class="crease" d="M11.2 14.3l8.3-9.8" stroke-width="1.4"></path>
  </svg>
</span>

<style>
  .app-icon {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    inline-size: calc(var(--s1) * 23);
    block-size: calc(var(--s1) * 23);
    border-radius: var(--r-app-icon);
    background: var(--app-icon-bg);
    box-shadow: var(--sh-app-icon);
  }
  .small {
    inline-size: calc(var(--s1) * 18);
    block-size: calc(var(--s1) * 18);
    border-radius: var(--r-app-icon-sm);
  }
  svg {
    inline-size: calc(var(--s1) * 12.5);
    block-size: calc(var(--s1) * 12.5);
  }
  .small svg {
    inline-size: calc(var(--s1) * 10);
    block-size: calc(var(--s1) * 10);
  }
  .wing {
    fill: var(--app-icon-fg);
  }
  .crease {
    stroke: var(--app-icon-bg);
  }
</style>
