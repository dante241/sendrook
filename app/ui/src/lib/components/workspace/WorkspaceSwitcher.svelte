<script lang="ts">
  import { tick } from 'svelte';
  import type { WorkspaceEntry } from '../../bindings';
  import { executeCommand, type CommandId } from '../../commands';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { bindingLabel, effectiveBindings } from '../../shortcuts';
  import { notify } from '../../stores/notify';
  import { settings } from '../../stores/settings';
  import { workspace } from '../../stores/workspace';
  import { untrustedRoots } from '../../trust';
  import Icon from '../../ui/Icon.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import { initials, shortPath, switchWorkspace, avatarColor } from './switching';

  // The open workspace in the sidebar's top row, next to the traffic lights and the sidebar toggle: its
  // avatar and name (the folder in the tooltip). It opens the workspace popover: a search field over the
  // recent workspaces (the open one marked, gone folders listed but disabled), then New Workspace…, Open
  // Folder…, Show in Finder and Manage Workspaces…. The focus stays in the search field: typing filters by
  // name and folder, the arrows move the highlighted row, Enter picks it, Escape clears the text and then
  // closes the popover, giving the focus back to the button.

  const tree = $derived($workspace.tree);
  const name = $derived(tree?.name ?? '');
  const root = $derived(tree?.root ?? '');
  const uid = $props.id();

  let open = $state(false);
  let entries = $state<WorkspaceEntry[]>([]);
  let query = $state('');
  /** Index of the highlighted row in `rows`, `-1` for none. */
  let active = $state(-1);
  let head = $state<HTMLElement>();
  let button = $state<HTMLButtonElement>();
  let list = $state<HTMLElement>();
  /** Recent workspaces whose scripts are not trusted, asked again when the trusted roots may have changed. */
  let untrusted = $state(new Set<string>());
  $effect(() => {
    const paths = entries.filter((e) => !e.missing).map((e) => e.path);
    void $settings?.trusted_workspaces;
    void untrustedRoots(paths).then((set) => (untrusted = set));
  });

  const bindings = $derived(effectiveBindings($settings?.shortcuts ?? {}));
  const hint = (id: CommandId) => {
    const b = bindings.get(id)?.[0];
    return b ? bindingLabel(b) : '';
  };

  /** Case and accent insensitive form for matching. */
  const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  const labelOf = (e: WorkspaceEntry) => (e.path === root ? name : e.name);

  const shown = $derived.by(() => {
    const q = fold(query.trim());
    if (!q) return entries;
    return entries.filter((e) => [labelOf(e), e.path, shortPath(e.path)].some((s) => fold(s).includes(q)));
  });

  interface Row {
    key: string;
    disabled: boolean;
    run: () => unknown;
  }

  const actions = $derived([
    { testid: 'ws-new', label: t('workspace-switch-new'), kbd: hint('new-workspace'), run: () => executeCommand('new-workspace') },
    { testid: 'ws-open', label: t('workspace-switch-open'), kbd: hint('open-folder'), run: () => executeCommand('open-folder') },
    { testid: 'ws-reveal', label: t('workspace-switch-reveal'), kbd: '', run: reveal },
    { testid: 'ws-manage', label: t('workspace-switch-manage'), kbd: '', run: () => executeCommand('open-workspaces') },
  ]);

  /** Every row the arrows walk, in order: the shown workspaces, then the actions. */
  const rows = $derived<Row[]>([
    ...shown.map((e) => ({
      key: e.path,
      disabled: e.missing,
      run: () => e.path !== root && switchWorkspace(() => workspace.open(e.path)),
    })),
    ...actions.map((a) => ({ key: a.testid, disabled: false, run: a.run })),
  ]);

  const optionId = (i: number) => `${uid}-opt-${i}`;

  /** The next row from `from` in direction `by` that can be picked, wrapping; `-1` when none can. */
  function next(from: number, by: 1 | -1): number {
    const n = rows.length;
    for (let step = 1; step <= n; step++) {
      const i = (((from + by * step) % n) + n) % n;
      if (!rows[i].disabled) return i;
    }
    return -1;
  }

  function setQuery(value: string) {
    query = value;
    // While filtering, the best match is highlighted so Enter opens it.
    active = value.trim() && shown.length > 0 && !shown[0].missing ? 0 : -1;
  }

  async function show() {
    query = '';
    active = -1;
    try {
      entries = await ipc.call('workspaces_list');
    } catch (e) {
      entries = [];
      notify.error(errorInfo(e));
    }
    open = true;
    await tick();
    head?.querySelector<HTMLInputElement>('[data-testid="ws-search"]')?.focus();
  }

  function close(refocus = true) {
    open = false;
    active = -1;
    if (refocus) button?.focus();
  }

  function toggle() {
    if (open) close();
    else void show();
  }

  /** Closes the popover, then runs the row's action; a disabled row does nothing. */
  function pick(i: number) {
    const row = rows[i];
    if (!row || row.disabled) return;
    close();
    void row.run();
  }

  async function move(to: number) {
    active = to;
    await tick();
    list?.querySelector(`#${CSS.escape(optionId(to))}`)?.scrollIntoView?.({ block: 'nearest' });
  }

  function onsearchkey(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const to = active < 0 && e.key === 'ArrowUp' ? next(0, -1) : next(active, e.key === 'ArrowDown' ? 1 : -1);
      if (to >= 0) void move(to);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      pick(active);
    } else if (e.key === 'Escape' && !query) {
      // With text, the field empties itself first.
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'Tab') {
      close(false);
    }
  }

  function onbuttonkey(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' && !open) {
      e.preventDefault();
      void show();
    }
  }

  // A press outside the head closes the popover.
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

<div class="ws-head" bind:this={head}>
  <button
    type="button"
    class="ws-btn"
    data-testid="ws-button"
    data-open={open}
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-label={t('workspace-switch-label', { name })}
    title={root}
    bind:this={button}
    onclick={toggle}
    onkeydown={onbuttonkey}
  >
    <span class="ws-ico sm tint-{avatarColor(name)}" data-testid="ws-initials" aria-hidden="true">{initials(name)}</span>
    <span class="ws-txt"><b>{name}</b></span>
    <span class="chev" aria-hidden="true"><Icon name="chevrons-up-down" size={11} /></span>
  </button>

  {#if open}
    <!-- The focus stays in the search field; a press on a row picks it without taking the focus. -->
    <div
      class="menu ws-menu"
      role="dialog"
      aria-label={t('workspace-switch-caption')}
      data-testid="ws-menu"
      tabindex="-1"
      onmousedown={(e) => (e.target as HTMLElement).closest('input') || e.preventDefault()}
    >
      <SearchField
        bind:value={() => query, setQuery}
        placeholderKey="workspace-switch-search"
        testid="ws-search"
        role="combobox"
        aria-expanded="true"
        aria-controls="{uid}-list"
        aria-autocomplete="list"
        aria-activedescendant={active >= 0 ? optionId(active) : undefined}
        autocomplete="off"
        spellcheck={false}
        onkeydown={onsearchkey}
      />
      <div class="ws-list" role="listbox" id="{uid}-list" aria-label={t('workspace-switch-caption')} bind:this={list}>
        <div role="group" aria-label={t('workspace-switch-recent')}>
          {#each shown as entry, i (entry.path)}
            {@const current = entry.path === root}
            {@const label = labelOf(entry)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              class={['mi', 'ws-item', current && 'cur', active === i && 'on', entry.missing && 'off']}
              role="option"
              tabindex="-1"
              id={optionId(i)}
              aria-selected={active === i}
              aria-current={current ? 'true' : undefined}
              aria-disabled={entry.missing}
              data-testid="ws-recent-item"
              data-path={entry.path}
              data-missing={entry.missing}
              title={entry.path}
              onpointermove={() => !entry.missing && active !== i && (active = i)}
              onclick={() => pick(i)}
            >
              <span class="ws-ico sm tint-{avatarColor(label)}" aria-hidden="true">{initials(label)}</span>
              <span class="ws-txt">
                <b>{label}</b><span>
                  {entry.missing ? t('workspace-switch-missing') : shortPath(entry.path)}
                  {#if untrusted.has(entry.path)}
                    <span data-testid="workspace-trust-label">{t('workspace-not-trusted')}</span>
                  {/if}
                </span>
              </span>
              <span class={['ws-check', !current && 'off']} aria-hidden="true"><Icon name="check" size={12} /></span>
            </div>
          {:else}
            <div class="mi off" role="presentation" data-testid="ws-none">{t('workspace-switch-none')}</div>
          {/each}
        </div>
        <div class="msep" aria-hidden="true"></div>
        <div role="group" aria-label={t('workspace-switch-actions')}>
          {#each actions as action, j (action.testid)}
            {@const i = shown.length + j}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              class={['mi', active === i && 'on']}
              role="option"
              tabindex="-1"
              id={optionId(i)}
              aria-selected={active === i}
              data-testid={action.testid}
              onpointermove={() => active !== i && (active = i)}
              onclick={() => pick(i)}
            >
              {action.label}{#if action.kbd}<span class="kbd">{action.kbd}</span>{/if}
            </div>
          {/each}
        </div>
      </div>
    </div>
  {/if}
</div>
