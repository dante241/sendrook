<script lang="ts">
  // New Monitor… or Edit: name, what it runs (a collection, folder or request of the workspace tree),
  // the environment, the schedule (every N minutes or a cron expression), notifications and whether it
  // runs. The engine checks the name and the schedule on save; its error marks the field it is about
  // and the sheet stays open. Delete asks first.
  import { onMount, untrack } from 'svelte';
  import type { ErrorInfo, Monitor_Serialize, Schedule, TreeNode_Serialize } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { loadtest, NO_ENV } from '../../stores/loadtest';
  import { notify } from '../../stores/notify';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';
  import { newUlid } from '../viewer/response-tools';

  let { monitor, onclose }: { monitor: Monitor_Serialize | null; onclose: () => void } = $props();

  const uid = $props.id();
  const KINDS = [
    { value: 'interval', labelKey: 'monitor-sheet-every' },
    { value: 'cron', labelKey: 'monitor-sheet-cron' },
  ] as const;
  const DEFAULT_MINUTES = 15;

  // Initial values only: the sheet edits one monitor.
  const initial = untrack(() => monitor);
  const startTarget = $loadtest.target.kind === 'item' ? $loadtest.target.id : '';
  let name = $state(initial?.name ?? '');
  let target = $state(initial?.target.kind === 'item' ? initial.target.id : startTarget);
  let environment = $state(initial ? (initial.environment ?? NO_ENV) : envName($loadtest.environment));
  let kind = $state<Schedule['kind']>(initial?.schedule.kind ?? 'interval');
  let minutes = $state(String(initial?.schedule.kind === 'interval' ? initial.schedule.minutes : DEFAULT_MINUTES));
  let cron = $state(initial?.schedule.kind === 'cron' ? initial.schedule.expr : '');
  let notifyOn = $state(initial?.notify ?? true);
  let enabled = $state(initial?.enabled ?? true);
  let targets = $state<{ value: string; label: string }[]>([]);
  let fieldError = $state<{ field: 'name' | 'schedule'; error: ErrorInfo } | null>(null);
  let saving = $state(false);
  let confirming = $state(false);

  /** The name of environment id `id` (monitors keep the name, as `--env` takes it). */
  function envName(id: string): string {
    return $loadtest.environments.find((e) => e.id === id)?.name ?? NO_ENV;
  }

  const environments = $derived.by(() => {
    const known = $loadtest.environments.map((e) => ({ value: e.name, label: e.name }));
    const kept = environment !== NO_ENV && !known.some((e) => e.value === environment) ? [{ value: environment, label: environment }] : [];
    return [{ value: NO_ENV, label: t('monitor-sheet-environment-none') }, ...known, ...kept];
  });

  /** Every collection, folder and request in tree order, named by its path (`Team API › Orders`). */
  function flatten(nodes: TreeNode_Serialize[], parent: string): { value: string; label: string }[] {
    return nodes.flatMap((n) => {
      const label = parent ? `${parent} › ${n.name}` : n.name;
      return [{ value: n.id, label }, ...flatten(n.children, label)];
    });
  }

  onMount(async () => {
    try {
      const tree = await ipc.call('workspace_tree');
      targets = flatten(tree.nodes, '');
      if (!targets.some((o) => o.value === target)) target = targets[0]?.value ?? '';
    } catch (e) {
      notify.error(errorInfo(e));
    }
  });

  function schedule(): Schedule {
    return kind === 'cron' ? { kind, expr: cron.trim() } : { kind, minutes: Math.trunc(Number(minutes)) || 0 };
  }

  function draft(): Monitor_Serialize {
    const sameTarget = initial?.target.kind === 'item' && initial.target.id === target;
    return {
      id: initial?.id ?? newUlid(),
      workspace_id: initial?.workspace_id ?? newUlid(),
      root: initial?.root ?? '',
      name: name.trim(),
      target: { kind: 'item', id: target },
      target_path: sameTarget ? initial.target_path : (targets.find((o) => o.value === target)?.label ?? ''),
      environment: environment === NO_ENV ? null : environment,
      schedule: schedule(),
      notify: notifyOn,
      enabled,
      mute_until_ms: initial?.mute_until_ms ?? null,
    };
  }

  async function save() {
    if (saving) return;
    saving = true;
    fieldError = null;
    try {
      await ipc.call('monitor_save', { monitor: draft() });
      await loadtest.settingsChanged();
      onclose();
    } catch (e) {
      const error = errorInfo(e);
      if (error.code === 'monitor.schedule_invalid') fieldError = { field: 'schedule', error };
      else if (error.code === 'saved.name_required') fieldError = { field: 'name', error };
      else notify.error(error);
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!initial) return;
    confirming = false;
    try {
      await ipc.call('monitor_delete', { id: initial.id });
      if ($loadtest.monitorId === initial.id) loadtest.setSection('monitors', null);
      await loadtest.settingsChanged();
      onclose();
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    void save();
  }

  const errorText = (field: 'name' | 'schedule') =>
    fieldError?.field === field ? tCode(fieldError.error.code, fieldError.error.detail) : undefined;
</script>

<Sheet title={t(initial ? 'monitor-sheet-title-edit' : 'monitor-sheet-title-new')} width="md" testid="monitor-sheet" {onclose}>
  <form id="{uid}-form" onsubmit={submit}>
    <Card>
      <FormRow label={t('monitor-sheet-name')} id="{uid}-name">
        <span class="answer">
          <TextField bind:value={name} aria-labelledby="{uid}-name" invalid={fieldError?.field === 'name'} help={errorText('name')} />
        </span>
      </FormRow>
      <FormRow label={t('monitor-sheet-target')} id="{uid}-target">
        <span class="answer">
          <PopUp bind:value={target} options={targets} aria-labelledby="{uid}-target" />
        </span>
      </FormRow>
      <FormRow label={t('monitor-sheet-environment')} id="{uid}-env">
        <span class="answer">
          <PopUp bind:value={environment} options={environments} aria-labelledby="{uid}-env" />
        </span>
      </FormRow>
      <FormRow label={t('monitor-sheet-schedule')}>
        <span class="schedule">
          <Segmented options={KINDS} bind:value={kind} label={t('monitor-sheet-schedule')} size="sm" />
          <span class="answer">
            {#if kind === 'interval'}
              <TextField
                bind:value={minutes}
                type="number"
                min="1"
                max="1440"
                aria-label={t('monitor-sheet-minutes')}
                invalid={fieldError?.field === 'schedule'}
                help={errorText('schedule')}
              />
            {:else}
              <TextField
                bind:value={cron}
                mono
                aria-label={t('monitor-sheet-cron-expr')}
                invalid={fieldError?.field === 'schedule'}
                help={errorText('schedule')}
              />
            {/if}
          </span>
        </span>
      </FormRow>
      <FormRow label={t('monitor-sheet-notify')}>
        <Switch bind:checked={notifyOn} label={t('monitor-sheet-notify')} />
      </FormRow>
      <FormRow label={t('monitor-sheet-enabled')}>
        <Switch bind:checked={enabled} label={t('monitor-sheet-enabled')} />
      </FormRow>
    </Card>
    <p class="cap drafts">{t('monitor-sheet-drafts-note')}</p>
  </form>
  {#snippet footer()}
    {#if initial}
      <Button variant="danger" onclick={() => (confirming = true)}>{t('monitor-sheet-delete')}</Button>
      <span class="grow"></span>
    {/if}
    <Button onclick={onclose}>{t('monitor-sheet-cancel')}</Button>
    <Button variant="default" disabled={saving} onclick={() => void save()}>{t('monitor-sheet-save')}</Button>
  {/snippet}
</Sheet>

{#if confirming && initial}
  <Alert
    titleKey="monitor-delete-title"
    title={t('monitor-delete-title', { name: initial.name })}
    onclose={() => (confirming = false)}
    actions={[
      { labelKey: 'monitor-delete-cancel', variant: 'normal', cancel: true, run: () => (confirming = false) },
      { labelKey: 'monitor-delete-confirm', variant: 'danger', run: () => void remove() },
    ]}
  />
{/if}

<style>
  .answer {
    display: flex;
    align-items: center;
    gap: var(--s2);
    inline-size: calc(var(--s1) * 60);
    max-inline-size: 100%;
  }
  .schedule {
    display: flex;
    align-items: center;
    gap: var(--s2);
    min-inline-size: 0;
  }
  .schedule .answer {
    inline-size: calc(var(--s1) * 30);
  }
  .answer > :global(*) {
    flex: 1;
    min-inline-size: 0;
  }
  .drafts {
    margin: var(--s2) 0 0;
  }
  .grow {
    flex: 1;
  }
</style>
