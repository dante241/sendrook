<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { executeCommand } from '../../commands';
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
  import { initials, pickFolder, shortPath, switchWorkspace } from './switching';

  // New Workspace: a name, the folder the workspace folder `<name>` is created inside, how it starts
  // (empty, the demo requests, or an import right after), a Git repository (when Git is installed),
  // the general .gitignore entries, whether it opens in a new window, and the files it will create.
  // Create stays disabled until both the name and the folder are there.

  /** `oncreated`: the workspace was created and opened in this window. */
  let { onclose, oncreated }: { onclose: () => void; oncreated?: () => void } = $props();

  let name = $state('');
  /** The parent folder. */
  let location = $state('');
  /** `Import` creates an empty workspace, then opens Import on it. */
  let template = $state<WorkspaceTemplate | 'Import'>('Demo');
  let git = $state(true);
  let gitignore = $state(true);
  let newWindow = $state(false);
  /** Whether the git command line is installed; null until asked. */
  let gitInstalled = $state<boolean | null>(null);
  let templates = $state<HTMLElement>();
  const uid = $props.id();

  onMount(() => {
    ipc.call('git_available').then(
      (ok) => (gitInstalled = ok),
      () => (gitInstalled = false),
    );
  });

  const TEMPLATES: { value: WorkspaceTemplate | 'Import'; key: string; icon: IconName; color?: 'gray' | 'purple'; testid: string }[] = [
    { value: 'Empty', key: 'empty', icon: 'plus', color: 'gray', testid: 'ws-template-empty' },
    { value: 'Demo', key: 'demo', icon: 'send', testid: 'ws-template-demo' },
    { value: 'Import', key: 'import', icon: 'arrow-down-to-line', color: 'purple', testid: 'ws-template-import' },
  ];

  /** Requests of the engine's demo template, per collection folder. */
  const DEMO = [
    { text: 'collections/demo/', count: 12 },
    { text: 'collections/auth/', count: 4 },
  ];

  const folder = $derived(name.trim());
  const ready = $derived(folder !== '' && location !== '');
  /** The workspace folder Create makes: `<name>` inside the chosen folder. */
  const target = $derived(location && folder ? `${location.replace(/[\\/]+$/, '')}${location.includes('\\') && !location.includes('/') ? '\\' : '/'}${folder}` : '');
  const gitOff = $derived(gitInstalled === false);

  /** The files Create writes: the manifest, the template's content, the per-machine state Git ignores, and `.gitignore`. */
  const tree: { text: string; note?: string; gap?: string; dim?: boolean }[] = $derived([
    { text: 'sendrook.yaml' },
    ...(template === 'Demo'
      ? [
          { text: 'environments/development.env.yaml' },
          ...DEMO.map((d) => ({ text: d.text, gap: '  ', note: t('workspace-new-tree-requests', { count: d.count }) })),
        ]
      : []),
    ...(template === 'Import' ? [{ text: t('workspace-new-tree-import'), dim: true }] : []),
    { text: '.sendrook/local.yaml', gap: '   ', note: t('workspace-new-tree-not-in-git'), dim: true },
    { text: '.gitignore', dim: true },
  ]);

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
    const parent = location;
    const title = folder;
    const current = get(workspace).tree?.root ?? null;
    const start: WorkspaceTemplate = template === 'Import' ? 'Empty' : template;
    const thenImport = template === 'Import';
    const repo = git && !gitOff;
    onclose();
    if (!newWindow || current === null) {
      await switchWorkspace(async () => {
        const created = await workspace.create(parent, title, start, repo, gitignore);
        if (created) oncreated?.();
        if (created && thenImport) await executeCommand('import-open');
        return created;
      });
      return;
    }
    try {
      const made = await ipc.call('workspace_create', { parent, name: title, template: start, git: repo, gitignore });
      await openInNewWindow({ type: 'workspace', path: made.tree.root });
      await ipc.call('workspace_open', { path: current });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

<Sheet titleKey="workspace-new-title" testid="new-workspace-sheet" {onclose}>
  {#snippet head(titleId)}
    <header class="sheet-head">
      <span class="ws-ico big tint-blue" aria-hidden="true">{initials(folder || t('workspace-new-name-placeholder'))}</span>
      <span class="heading">
        <b id={titleId}>{t('workspace-new-title')}</b>
        <span class="cap">{t('workspace-new-subtitle')}</span>
      </span>
    </header>
  {/snippet}
  <div class="stack">
    <div class="box">
      <FormRow label={t('workspace-new-name')} id="{uid}-name">
        <span class="line">
          <TextField bind:value={name} testid="nw-name" aria-labelledby="{uid}-name" placeholder={t('workspace-new-name-placeholder')} />
        </span>
      </FormRow>
      <FormRow label={t('workspace-new-location')} hint={t('workspace-new-location-hint')} id="{uid}-location">
        <span class="line wide">
          <TextField
            value={shortPath(location)}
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
      <FormRow label={t('workspace-new-git')} hint={t(gitOff ? 'workspace-new-git-missing' : 'workspace-new-git-hint')}>
        <Switch checked={git && !gitOff} onchange={(e) => (git = e.currentTarget.checked)} disabled={gitOff} label={t('workspace-new-git')} testid="nw-git" />
      </FormRow>
      <FormRow label={t('workspace-new-gitignore')} hint={t(gitignore ? 'workspace-new-gitignore-hint' : 'workspace-new-gitignore-off')}>
        <Switch bind:checked={gitignore} label={t('workspace-new-gitignore')} testid="nw-gitignore" />
      </FormRow>
      <FormRow label={t('workspace-new-window')}>
        <Switch bind:checked={newWindow} label={t('workspace-new-window')} testid="nw-new-window" />
      </FormRow>
    </div>

    {#if location}
      <div class="stack tight">
        <b id="{uid}-tree" class="start">{t('workspace-new-tree')}</b>
        <div class="code tree-prev" role="tree" aria-labelledby="{uid}-tree" data-testid="nw-tree">
          <div class="cl" role="treeitem" aria-selected="false"><span class="k">{folder || t('workspace-new-name-placeholder')}/</span></div>
          {#each tree as file, i (file.text)}
            <div class="cl" role="treeitem" aria-selected="false" data-testid="nw-tree-file">
              <span class={{ c: file.dim }}>{i === tree.length - 1 ? '└─' : '├─'} {file.text}{#if file.note}<span class="gloss">{file.gap}{file.note}</span>{/if}</span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <span class="cap target" data-testid="nw-target">{shortPath(target)}</span>
    <Button onclick={onclose}>{t('workspace-new-cancel')}</Button>
    <Button variant="default" testid="nw-create" disabled={!ready} onclick={create}>{t('workspace-new-create')}</Button>
  {/snippet}
</Sheet>

<style>
  .big {
    width: calc(var(--s1) * 9);
    height: calc(var(--s1) * 9);
    border-radius: var(--r-md);
    font-size: var(--fs-chrome);
  }
  .heading {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .heading b {
    font-size: var(--fs-title);
    font-weight: var(--fw-bold);
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 3.5);
  }
  .gloss {
    white-space: pre;
  }
  .stack.tight {
    gap: var(--s15);
  }
  .start {
    font-size: var(--fs-note);
    font-weight: var(--fw-semibold);
  }
  .line {
    display: flex;
    flex: 1 1 calc(var(--s1) * 65);
    gap: var(--s2);
    min-inline-size: 0;
  }
  /* The folder field and its button take more of the row, so the hint wraps under the label. */
  .line.wide {
    flex-basis: calc(var(--s1) * 74);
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
