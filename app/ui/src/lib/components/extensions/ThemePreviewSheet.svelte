<script lang="ts">
  // A theme file before it is installed: its swatch, name, author and modes, the warnings the engine
  // found (translated by code), then Cancel and Install; a file whose theme is already installed also
  // offers Replace, which overwrites it.
  import { t, tCode } from '../../i18n';
  import { dismissPreview, installPreviewed, type PendingTheme } from '../../stores/extensions';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import ThemeSwatch from './ThemeSwatch.svelte';

  let { pending }: { pending: PendingTheme } = $props();

  const info = $derived(pending.preview.info);
  const warnings = $derived(pending.preview.warnings);
  const modes = $derived(info.light && info.dark ? 'both' : info.dark ? 'dark' : 'light');
</script>

<Sheet title={t('extensions-preview-title', { name: info.name })} width="sm" testid="ext-preview-sheet" onclose={dismissPreview}>
  <div class="theme">
    <ThemeSwatch swatch={info.swatch} />
    <span class="facts">
      <b>{info.name}</b>
      {#if info.author}<span class="cap">{t('extensions-preview-author', { author: info.author })}</span>{/if}
      <span class="cap">{t('extensions-theme-modes', { modes })}</span>
    </span>
  </div>
  {#if pending.preview.replaces}
    <p class="cap">{t('extensions-preview-replaces')}</p>
  {/if}
  {#if warnings.length}
    <b class="grp-t">{t('extensions-preview-warnings')}</b>
    <Card>
      <ul class="warnings">
        {#each warnings as w, i (i)}
          <li data-testid="ext-preview-warning" data-code={w.code}><Icon name="triangle-alert" size={12} />{tCode(w.code, w.args)}</li>
        {/each}
      </ul>
    </Card>
  {/if}
  {#snippet footer()}
    <Button testid="ext-preview-cancel" onclick={dismissPreview}>{t('extensions-cancel')}</Button>
    {#if pending.preview.replaces}
      <Button testid="ext-preview-replace" onclick={() => installPreviewed(true)}>{t('extensions-preview-replace')}</Button>
    {/if}
    <Button variant="default" testid="ext-preview-install" onclick={() => installPreviewed(false)}>{t('extensions-preview-install')}</Button>
  {/snippet}
</Sheet>

<style>
  .theme {
    display: flex;
    align-items: center;
    gap: var(--s4);
  }
  .facts {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }
  .warnings {
    margin: 0;
    padding: var(--s3);
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--s15);
  }
  .warnings li {
    display: flex;
    align-items: baseline;
    gap: var(--s15);
  }
</style>
