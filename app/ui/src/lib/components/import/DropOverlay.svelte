<script lang="ts">
  import { t } from '../../i18n';
  import Icon from '../../ui/Icon.svelte';

  /** Files being dragged over the window (at least one). The overlay names them; nothing is read yet. */
  let { paths }: { paths: string[] } = $props();

  const name = $derived(paths[0]?.split(/[\\/]/).filter(Boolean).pop() ?? '');
</script>

<!-- `.drop` (components.css): the dashed accent frame on the accent wash, inset in the content area. -->
<div class="drop" role="status" data-testid="drop-overlay">
  <span class="ic"><Icon name="arrow-down-to-line" size={40} /></span>
  <b data-testid="drop-overlay-title">{t('import-drop-title')}</b>
  <span class="cap" data-testid="drop-overlay-caption">{t('import-drop-caption', { count: paths.length, name })}</span>
</div>

<style>
  /* It only shows what is dragged, so it never takes the pointer. */
  .drop {
    color: var(--fg);
    pointer-events: none;
  }
  .ic {
    display: flex;
    color: var(--accent);
  }
  b {
    font-size: var(--fs-title);
    font-weight: var(--fw-semibold);
  }
  b,
  .cap {
    max-inline-size: calc(100% - 2 * var(--s3));
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
