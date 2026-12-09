<script lang="ts">
  import { tick } from 'svelte';
  import { executeCommand, type CommandId } from '../../commands';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { bindingLabel, effectiveBindings } from '../../shortcuts';
  import { notify } from '../../stores/notify';
  import { settings } from '../../stores/settings';
  import { workspace } from '../../stores/workspace';
  import Icon from '../../ui/Icon.svelte';
  import { basename, initials, shortPath, switchWorkspace, tileColor } from './switching';

  // The sidebar head: the open workspace (initials, name, folder) and its menu of recent workspaces,
  // New Workspace…, Open Folder…, Show in Finder and Workspace Settings…; the read-only banner below.

  const tree = $derived($workspace.tree);
  const name = $derived(tree?.name ?? '');
  const root = $derived(tree?.root ?? '');

  let open = $state(false);
  let recent = $state<string[]>([]);
  let head = $state<HTMLElement>();
  let button = $state<HTMLButtonElement>();
  let menu = $state<HTMLElement>();
  /** `data-key` of the highlighted item: the focused one, or the one under the pointer. */
  let hot = $state<string | null>(null);

  const bindings = $derived(effectiveBindings($settings?.shortcuts ?? {}));
  const hint = (id: CommandId) => {
    const b = bindings.get(id)?.[0];
    return b ? bindingLabel(b) : '';
  };

  const items = () => Array.from(menu?.querySelectorAll<HTMLElement>('[role^="menuitem"]') ?? []);

  async function show() {
    try {
      recent = await ipc.call('workspace_recent');
    } catch (e) {
      recent = [];
      notify.error(errorInfo(e));
    }
    open = true;
    await tick();
    (menu?.querySelector<HTMLElement>('[aria-checked="true"]') ?? items()[0])?.focus();
  }

  function close(refocus = true) {
    open = false;
    hot = null;
    if (refocus) button?.focus();
  }

  function toggle() {
    if (open) close();
    else void show();
  }

  /** Closes the menu, then runs the item's action. */
  function choose(run: () => unknown) {
    close();
    void run();
  }

  function onkeydown(e: KeyboardEvent) {
    const all = items();
    const at = all.indexOf(document.activeElement as HTMLElement);
    const to: Record<string, number> = {
      ArrowDown: (at + 1) % all.length,
      ArrowUp: (at - 1 + all.length) % all.length,
      Home: 0,
      End: all.length - 1,
    };
    if ((e.key === 'Enter' || e.key === ' ') && at >= 0) {
      e.preventDefault();
      all[at].click();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'Tab') {
      close(false);
    } else if (e.key in to && all.length > 0) {
      e.preventDefault();
      all[to[e.key]].focus();
    }
  }

  // A press outside the head closes the menu.
  $effect(() => {
    if (!open) return;
    const outside = (e: PointerEvent) => {
      if (!head?.contains(e.target as Node)) close(false);
    };
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  });

  async function reveal() {
    try {
      await ipc.call('workspace_reveal');
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

{#snippet action(testid: string, label: string, run: () => unknown, kbd = '')}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    class={['mi', hot === testid && 'on']}
    role="menuitem"
    tabindex="-1"
    data-testid={testid}
    data-key={testid}
    onpointerenter={() => (hot = testid)}
    onclick={() => choose(run)}
  >
    {label}{#if kbd}<span class="kbd">{kbd}</span>{/if}
  </div>
{/snippet}

<div class="side-head" bind:this={head}>
  <button
    type="button"
    class="ws-btn switch"
    data-testid="ws-button"
    data-open={open}
    aria-haspopup="menu"
    aria-expanded={open}
    aria-label={t('workspace-switch-label', { name })}
    title={root}
    bind:this={button}
    onclick={toggle}
  >
    <span class="ws-ico tint-{tileColor(root)}" data-testid="ws-initials" aria-hidden="true">{initials(name)}</span>
    <span class="ws-txt"><b>{name}</b><span>{shortPath(root)}</span></span>
    <Icon name="chevron-down" size={11} />
  </button>

  {#if tree?.read_only}
    <p class="readonly" role="status" data-testid="ws-readonly">{t('workspace-readonly')}</p>
  {/if}

  {#if open}
    <!-- Items keep the focus themselves (roving, arrows move it); Enter or Space picks the focused one. -->
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div
      class="menu ws-menu"
      role="menu"
      aria-label={t('workspace-switch-caption')}
      data-testid="ws-menu"
      tabindex="-1"
      bind:this={menu}
      {onkeydown}
      onfocusin={(e) => (hot = (e.target as HTMLElement).dataset.key ?? null)}
    >
      <div class="ws-cap" aria-hidden="true">{t('workspace-switch-caption')}</div>
      {#each recent as path (path)}
        {@const current = path === root}
        {@const label = current ? name : basename(path)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          class={['mi', 'ws-item', hot === path && 'on']}
          role="menuitemradio"
          aria-checked={current}
          data-testid="ws-recent-item"
          data-path={path}
          data-key={path}
          title={path}
          tabindex="-1"
          onpointerenter={() => (hot = path)}
          onclick={() => choose(() => !current && switchWorkspace(() => workspace.open(path)))}
        >
          <span class="ws-ico sm tint-{tileColor(path)}" aria-hidden="true">{initials(label)}</span>
          <span class="ws-txt"><b>{label}</b><span>{shortPath(path)}</span></span>
          <span class={['ws-check', !current && 'off']} aria-hidden="true"><Icon name="check" size={12} /></span>
        </div>
      {/each}
      {#if recent.length > 0}<div class="msep" role="separator"></div>{/if}
      {@render action('ws-new', t('workspace-switch-new'), () => executeCommand('new-workspace'), hint('new-workspace'))}
      {@render action('ws-open', t('workspace-switch-open'), () => executeCommand('open-folder'), hint('open-folder'))}
      <div class="msep" role="separator"></div>
      {@render action('ws-reveal', t('workspace-switch-reveal'), reveal)}
      {@render action('ws-manage', t('workspace-switch-manage'), () => executeCommand('open-workspaces'))}
    </div>
  {/if}
</div>

<style>
  /* The switcher draws no frame of its own: only the hover and open fill of the kit. */
  .switch {
    border: 0;
  }
  .switch:not(:hover, [data-open='true']) {
    background: transparent;
  }
  .tint-blue {
    background: var(--tile-blue);
  }
  .tint-purple {
    background: var(--tile-purple);
  }
  .tint-orange {
    background: var(--tile-orange);
  }
  .tint-teal {
    background: var(--tile-teal);
  }
  .tint-green {
    background: var(--tile-green);
  }
  .tint-gray {
    background: var(--tile-gray);
  }
  .readonly {
    margin: 0;
    padding: var(--s15) var(--s3);
    border-radius: var(--r-sm);
    background: color-mix(in oklch, var(--err), transparent 88%);
    color: var(--fg);
    font-size: var(--fs-chrome);
  }
</style>
