<script lang="ts">
  // The Sendrook app icon (logo E, D61): the S route with its start dot and arrow on the violet tile;
  // 92 px, or 72 px when `small`.
  let { small = false }: { small?: boolean } = $props();
  const uid = $props.id();
</script>

<span class={['app-icon', small && 'small']} aria-hidden="true">
  <svg viewBox="4 4 92 92" fill="none">
    <defs>
      <linearGradient id="{uid}-tile" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" class="tile-top"></stop>
        <stop offset="1" class="tile-bottom"></stop>
      </linearGradient>
      <linearGradient id="{uid}-rim" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" class="rim" stop-opacity="0.45"></stop>
        <stop offset="0.5" class="rim" stop-opacity="0"></stop>
      </linearGradient>
    </defs>
    <rect x="4" y="4" width="92" height="92" rx="22" fill="url(#{uid}-tile)"></rect>
    <rect x="4.75" y="4.75" width="90.5" height="90.5" rx="21.25" stroke="url(#{uid}-rim)" stroke-width="1.5"></rect>
    <g class="route" stroke-width="9" stroke-linecap="round" stroke-linejoin="round">
      <path d="M28 76H56a13 13 0 0 0 0-26H44a13 13 0 0 1 0-26H68"></path>
      <path d="M61 13l12 11-12 11"></path>
    </g>
    <circle class="dot" cx="28" cy="76" r="7"></circle>
  </svg>
</span>

<style>
  .app-icon {
    display: flex;
    flex: none;
    inline-size: calc(var(--s1) * 23);
    block-size: calc(var(--s1) * 23);
    border-radius: var(--r-app-icon);
    box-shadow: var(--sh-app-icon);
  }
  .small {
    inline-size: calc(var(--s1) * 18);
    block-size: calc(var(--s1) * 18);
    border-radius: var(--r-app-icon-sm);
  }
  svg {
    inline-size: 100%;
    block-size: 100%;
  }
  .tile-top {
    stop-color: var(--app-icon-bg-top);
  }
  .tile-bottom {
    stop-color: var(--app-icon-bg-bottom);
  }
  .rim {
    stop-color: var(--app-icon-fg);
  }
  .route {
    stroke: var(--app-icon-fg);
  }
  .dot {
    fill: var(--app-icon-dot);
  }
</style>
