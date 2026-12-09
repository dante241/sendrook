<script lang="ts">
  import { tick } from 'svelte';
  import { get } from 'svelte/store';
  import type { WorkspaceTemplate } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import IconTile from '../../ui/IconTile.svelte';
  import type { IconName } from '../../ui/icons';
  import Sheet from '../../ui/Sheet.svelte';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';
  import { openInNewWindow } from '../../windows';
  import { pickFolder, switchWorkspace } from './switching';

  // New Workspace: a name, the folder that holds the workspace files, a template, and whether it opens
  // in a new window. Create stays disabled until both the name and the folder are there.

  let { onclose }: { onclose: () => void } = $props();

  let name = $state('');
  let location = $state('');
  let template = $state<WorkspaceTemplate>('Demo');
  let newWindow = $state(false);
  let templates = $state<HTMLElement>();
  const uid = $props.id();

  const TEMPLATES: { value: WorkspaceTemplate; key: string; icon: IconName; color?: 'gray'; testid: string }[] = [
    { value: 'Empty', key: 'empty', icon: 'plus', color: 'gray', testid: 'ws-template-empty' },
    { value: 'Demo', key: 'demo', icon: 'send', testid: 'ws-template-demo' },
  ];

  const ready = $derived(name.trim() !== '' && location !== '');

  async function choose() {
    const path = await pickFolder('workspace-pick-location');
    if (path) location = path;
  }

  async function pickTemplate(e: KeyboardEvent, at: number) {
    const n = TEMPLATES.length;
    const step: Record<string, number> = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 };
    if (!(e.key in step)) return;
    e.preventDefault();
    const to = (at + step[e.key] + n) % n;
    template = TEMPLATES[to].value;
    await tick();
    templates?.querySelectorAll<HTMLElement>('[role="radio"]')[to]?.focus();
  }

  /**
   * In this window: switches to the new workspace (asking first about unsaved drafts). In a new window:
   * the engine creates it (binding this window to it), the new window opens onto it, and this window
   * goes back to the workspace it shows.
   */
  async function create() {
    if (!ready) return;
    const path = location;
    const title = name.trim();
    const current = get(workspace).tree?.root ?? null;
    onclose();
    if (!newWindow || current === null) {
      await switchWorkspace(() => workspace.create(path, title, template));
      return;
    }
    try {
      await ipc.call('workspace_create', { path, name: title, template });
      await openInNewWindow({ type: 'workspace', path });
      await ipc.call('workspace_open', { path: current });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

<Sheet titleKey="workspace-new-title" testid="new-workspace-sheet" {onclose}>
  <div class="stack">
    <span class="cap">{t('workspace-new-subtitle')}</span>
    <div class="box">
      <FormRow label={t('workspace-new-name')} id="{uid}-name">
        <span class="line">
          <TextField bind:value={name} testid="nw-name" aria-labelledby="{uid}-name" placeholder={t('workspace-new-name-placeholder')} />
        </span>
      </FormRow>
      <FormRow label={t('workspace-new-location')} hint={t('workspace-new-location-hint')} id="{uid}-location">
        <span class="line">
          <TextField
            value={location}
            mono
            readonly
            testid="nw-location"
            aria-labelledby="{uid}-location"
            placeholder={t('workspace-new-location-none')}
          />
          <Button testid="nw-choose" onclick={choose}>{t('workspace-new-choose')}</Button>
        </span>
      </FormRow>
    </div>

    <div class="stack tight">
      <b id="{uid}-start" class="start">{t('workspace-new-start')}</b>
      <div class="tpl-grid" role="radiogroup" aria-labelledby="{uid}-start" bind:this={templates}>
        {#each TEMPLATES as tpl, i (tpl.value)}
          {@const on = template === tpl.value}
          <button
            type="button"
            class={['tpl', on && 'on']}
            role="radio"
            aria-checked={on}
            tabindex={on ? 0 : -1}
            data-testid={tpl.testid}
            onclick={() => (template = tpl.value)}
            onkeydown={(e) => pickTemplate(e, i)}
          >
            <IconTile name={tpl.icon} color={tpl.color} />
            <b>{t(`workspace-new-template-${tpl.key}`)}</b>
            <span>{t(`workspace-new-template-${tpl.key}-desc`)}</span>
          </button>
        {/each}
      </div>
    </div>

    <div class="box">
      <FormRow label={t('workspace-new-window')}>
        <Switch bind:checked={newWindow} label={t('workspace-new-window')} testid="nw-new-window" />
      </FormRow>
    </div>
  </div>

  {#snippet footer()}
    <span class="cap target">{location}</span>
    <Button onclick={onclose}>{t('workspace-new-cancel')}</Button>
    <Button variant="default" testid="nw-create" disabled={!ready} onclick={create}>{t('workspace-new-create')}</Button>
  {/snippet}
</Sheet>

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
  }
  .stack.tight {
    gap: var(--s15);
  }
  .start {
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .line {
    display: flex;
    flex: 1 1 calc(var(--s8) * 6);
    gap: var(--s2);
    min-inline-size: 0;
  }
  .line > :global(:first-child) {
    flex: 1;
    min-inline-size: 0;
  }
  .target {
    margin-inline-end: auto;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
