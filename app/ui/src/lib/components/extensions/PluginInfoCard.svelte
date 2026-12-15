<script lang="ts">
  // What a plugin provides (auth types, template functions, importers, themes, each kind by name), the
  // limits every plugin call runs under and where the plugin was installed from.
  import type { PluginInfo, PluginLimitsInfo } from '../../bindings';
  import { t } from '../../i18n';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';

  let { info, limits }: { info: PluginInfo; limits: PluginLimitsInfo } = $props();

  const byName = (a: string, b: string) => a.localeCompare(b);

  const provides = $derived.by(() => {
    const p = info.manifest.provides ?? {};
    return [
      ...(p.auth ?? []).map((x) => x.label).sort(byName).map((label) => t('extensions-plugin-provides-auth', { label })),
      ...[...(p.functions ?? [])].sort(byName).map((name) => t('extensions-plugin-provides-function', { name })),
      ...(p.importers ?? []).map((x) => x.label).sort(byName).map((label) => t('extensions-plugin-provides-importer', { label })),
      ...(p.themes ?? [])
        .map((x) => String((x as { name?: unknown } | null)?.name ?? ''))
        .sort(byName)
        .map((name) => t('extensions-plugin-provides-theme', { name })),
    ];
  });
</script>

<Card testid="ext-plugin-info">
  {#if provides.length}
    <FormRow label={t('extensions-plugin-provides')} testid="ext-plugin-provides">
      <span class="val">
        {#each provides as line, i (i)}<span>{line}</span>{/each}
      </span>
    </FormRow>
  {/if}
  <FormRow label={t('extensions-plugin-limits')} testid="ext-plugin-limits">
    <small class="val dim">
      {t('extensions-plugin-limits-value', { seconds: limits.timeout_ms / 1000, megabytes: limits.memory_bytes / 1048576 })}
    </small>
  </FormRow>
  <FormRow label={t('extensions-plugin-source')} testid="ext-plugin-source">
    <span class="val mono" title={info.installed.source}>{info.source_display}</span>
  </FormRow>
</Card>

<style>
  .val {
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    text-align: end;
    overflow-wrap: anywhere;
  }
  .dim {
    color: var(--fg-2);
  }
</style>
