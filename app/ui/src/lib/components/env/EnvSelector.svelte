<script lang="ts">
  import { currentLang, t } from '../../i18n';
  import { env } from '../../stores/env';
  import { sortedEnvironments } from './sorted';

  // The active environment of the workspace ("No environment" first, then names in collation order)
  // and the button opening "Manage environments".
  let { onmanage }: { onmanage: () => void } = $props();

  const snapshot = env.snapshot;
  const environments = $derived(sortedEnvironments($snapshot?.environments ?? [], currentLang()));
  const active = $derived($snapshot?.active ?? '');
  const activeName = $derived(environments.find((e) => e.id === active)?.name ?? t('env-none'));

  async function choose(e: Event & { currentTarget: HTMLSelectElement }) {
    const select = e.currentTarget;
    await env.select(select.value || null);
    // A failed switch leaves the shown choice on the real active environment.
    select.value = $snapshot?.active ?? '';
  }
</script>

<div class="env">
  <select data-testid="env-select" aria-label={t('env-select-label')} title={activeName} value={active} onchange={choose}>
    <option value="">{t('env-none')}</option>
    {#each environments as e (e.id)}
      <option value={e.id}>{e.name}</option>
    {/each}
  </select>
  <button type="button" class="subtle" data-testid="env-manage" title={t('env-manage')} onclick={onmanage}>
    {t('env-manage')}
  </button>
</div>

<style>
  .env {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-inline-size: 0;
  }
  select {
    min-inline-size: 0;
    max-inline-size: calc(var(--space-8) * 6);
    text-overflow: ellipsis;
  }
  button {
    flex: none;
    white-space: nowrap;
  }
</style>
