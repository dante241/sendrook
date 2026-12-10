<script lang="ts">
  import { t } from '../../i18n';
  import { env } from '../../stores/env';
  import Button from '../../ui/Button.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import { envMode, envScope } from './env-view';

  // Toolbar controls of the environments view for the chosen environment: its table or the text of
  // its file, Duplicate (the copy is shown next) and Use This Environment (In Use on the active one).

  const MODES = [
    { value: 'table', labelKey: 'env-view-table', testid: 'env-view-table' },
    { value: 'yaml', labelKey: 'env-view-yaml', testid: 'env-view-yaml' },
  ] as const;

  const snapshot = env.snapshot;
  const scope = $derived($envScope);
  const selected = $derived(scope.kind === 'env' ? ($snapshot?.environments.find((e) => e.id === scope.id) ?? null) : null);
  const active = $derived($snapshot?.active ?? null);

  async function duplicate(id: string) {
    const copy = await env.duplicate(id);
    if (copy) envScope.set({ kind: 'env', id: copy.id });
  }
</script>

{#if selected}
  <Segmented options={MODES} value={$envMode} label={t('env-view-label')} testid="env-view" onchange={(m) => envMode.set(m)} />
  <span class="vsep" aria-hidden="true"></span>
  <Button testid="env-duplicate" onclick={() => void duplicate(selected.id)}>{t('env-duplicate')}</Button>
  <Button variant="default" testid="env-use" disabled={selected.id === active} onclick={() => void env.select(selected.id)}>
    {t(selected.id === active ? 'env-in-use' : 'env-use')}
  </Button>
{/if}
