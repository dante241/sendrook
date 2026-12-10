<script lang="ts">
  import type { ConflictKind, RequestConflict_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { findNode, workspace } from '../../stores/workspace';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Table from '../../ui/Table.svelte';
  import { changedFields, fieldText } from './conflict-fields';

  // Asks which version wins when an open request changed on disk while it had unsaved edits: what the
  // disk and the tab each changed since the version both started from, and Compare… to see the two
  // versions side by side before choosing.
  let { id, kind, onclose }: { id: string; kind: ConflictKind; onclose: () => void } = $props();

  const name = $derived(findNode($workspace.tree, id)?.name ?? id);
  const deleted = $derived(kind === 'DeletedOnDisk');

  let versions = $state<RequestConflict_Serialize | null>(null);
  let comparing = $state(false);

  $effect(() => {
    const current = id;
    void kind;
    versions = null;
    ipc
      .call('request_conflict_versions', { id: current })
      .then((v) => {
        if (current === id) versions = v;
      })
      .catch((e) => notify.error(errorInfo(e)));
  });

  const disk = $derived(versions && !deleted ? changedFields(versions.base, versions.disk) : []);
  const mine = $derived(versions ? changedFields(versions.base, versions.mine) : []);
  /** Parts in which the two versions differ, shown side by side. */
  const differing = $derived(versions ? changedFields(versions.disk, versions.mine) : []);

  const keepMine = () => workspace.resolveConflict(id, 'KeepMine');
  const takeDisk = () => workspace.resolveConflict(id, 'TakeDisk');
  const takeKey = $derived(deleted ? 'tabs-conflict-take-deleted' : 'tabs-conflict-take-disk');
</script>

{#if comparing && versions}
  {@const v = versions}
  <Sheet titleKey="tabs-conflict-compare-title" width="table" flush testid="conflict-compare" onclose={() => (comparing = false)}>
    <Table>
      <thead>
        <tr>
          <th class="field">{t('tabs-conflict-field')}</th>
          <th>{t('tabs-conflict-on-disk')}</th>
          <th>{t('tabs-conflict-your-tab')}</th>
        </tr>
      </thead>
      <tbody>
        {#each differing as field (field)}
          {@const theirs = deleted ? null : fieldText(v.disk, field)}
          {@const ours = fieldText(v.mine, field)}
          <tr data-testid="conflict-compare-row" data-field={field}>
            <td class="mono">{field}</td>
            <td class="mono side" class:dim={theirs === null} data-testid="conflict-compare-disk">{theirs ?? t('tabs-conflict-absent')}</td>
            <td class="mono side" class:dim={ours === null} data-testid="conflict-compare-mine">{ours ?? t('tabs-conflict-absent')}</td>
          </tr>
        {/each}
      </tbody>
    </Table>
    {#snippet footer()}
      <Button testid="conflict-compare-back" onclick={() => (comparing = false)}>{t('tabs-conflict-back')}</Button>
      <span class="sp"></span>
      <Button testid="conflict-compare-take-disk" onclick={takeDisk}>{t(takeKey)}</Button>
      <Button variant="default" testid="conflict-compare-keep-mine" onclick={keepMine}>{t('tabs-conflict-keep-mine')}</Button>
    {/snippet}
  </Sheet>
{:else}
  <Alert
    titleKey={deleted ? 'tabs-conflict-title-deleted' : 'tabs-conflict-title'}
    title={versions?.file && !deleted ? t('tabs-conflict-title-file', { file: versions.file }) : undefined}
    message={t(deleted ? 'tabs-conflict-deleted' : 'tabs-conflict-changed', { name })}
    testid="conflict-alert"
    wide
    {onclose}
    actions={[
      { labelKey: 'tabs-conflict-keep-mine', variant: 'default', testid: 'conflict-keep-mine', run: keepMine },
      { labelKey: takeKey, variant: 'normal', testid: 'conflict-take-disk', run: takeDisk },
      ...(versions ? [{ labelKey: 'tabs-conflict-compare', variant: 'normal' as const, testid: 'conflict-compare', run: () => (comparing = true) }] : []),
    ]}
  >
    {#snippet icon()}
      <span class="doc" aria-hidden="true"><Icon name="file-check" size={30} /></span>
    {/snippet}
    {#if disk.length || mine.length}
      <div class="fields">
      <Card testid="conflict-fields">
        {#if disk.length}
          <FormRow compact label={t('tabs-conflict-on-disk')} testid="conflict-disk-fields"><span class="mono list">{disk.join(', ')}</span></FormRow>
        {/if}
        {#if mine.length}
          <FormRow compact label={t('tabs-conflict-your-tab')} testid="conflict-mine-fields"><span class="mono list">{mine.join(', ')}</span></FormRow>
        {/if}
      </Card>
      </div>
    {/if}
  </Alert>
{/if}

<style>
  .doc {
    display: flex;
    align-items: center;
    justify-content: center;
    inline-size: calc(var(--s1) * 14);
    block-size: calc(var(--s1) * 14);
    border-radius: var(--r-xl);
    background: var(--fill-2);
    color: var(--link);
  }
  .list {
    font-size: var(--fs-small);
  }
  .fields {
    inline-size: 100%;
    text-align: start;
    font-size: var(--fs-small);
  }
  .field {
    inline-size: calc(var(--s1) * 30);
  }
  .side {
    white-space: pre-wrap;
    vertical-align: top;
  }
  .sp {
    flex: 1;
  }
</style>
