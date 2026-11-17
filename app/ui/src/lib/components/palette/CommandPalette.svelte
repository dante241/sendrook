<script lang="ts">
  import { tick } from 'svelte';
  import { commandList, executeCommand, type CommandId } from '../../commands';
  import { t } from '../../i18n';
  import { searchPalette, type PaletteRequest } from '../../palette-search';
  import { isMac } from '../../shortcuts';
  import EmptyState from '../common/EmptyState.svelte';
  import Modal from '../common/Modal.svelte';

  // Command palette: a combobox over requests, open tabs and catalog commands. Searching is local
  // (no IPC per key); choosing a request or tab asks the parent to open it, choosing a command runs it
  // through the catalog after the palette has closed and handed focus back.
  let {
    open,
    requests,
    tabs,
    onopenrequest,
    onclose,
  }: {
    open: boolean;
    requests: PaletteRequest[];
    tabs: { id: string; label: string }[];
    onopenrequest: (id: string) => void;
    onclose: () => void;
  } = $props();

  type Option =
    | { kind: 'request'; id: string; label: string; request?: PaletteRequest }
    | { kind: 'command'; id: CommandId; label: string; enabled: boolean; reason?: string };

  const uid = $props.id();
  let query = $state('');
  let active = $state(0);
  let list = $state<HTMLElement>();

  const result = $derived.by(() => {
    const commands = commandList().map((c) => ({ ...c, label: t(c.labelKey) }));
    const found = searchPalette(query, requests, commands);
    const options: Option[] = found.items.map((item) => {
      if (item.kind === 'request') {
        return { kind: 'request', id: item.request.id, label: item.request.name, request: item.request };
      }
      const command = commands.find((c) => c.id === item.command.id)!;
      const state = command.available();
      const reason = !state.enabled && state.reasonKey ? t(state.reasonKey) : undefined;
      return { kind: 'command', id: command.id, label: command.label, enabled: state.enabled, reason };
    });
    // Empty query: the open tabs come first, then every command.
    if (query.trim() === '') {
      const open: Option[] = tabs.map((tab) => ({ kind: 'request', id: tab.id, label: tab.label }));
      return { options: [...open, ...options], total: open.length + found.total };
    }
    return { options, total: found.total };
  });

  const optionId = (i: number) => `${uid}-option-${i}`;

  $effect(() => {
    void query;
    active = 0;
  });

  $effect(() => {
    if (open) return;
    query = '';
  });

  async function scrollActive() {
    await tick();
    list?.querySelector(`#${CSS.escape(optionId(active))}`)?.scrollIntoView({ block: 'nearest' });
  }

  function move(to: number) {
    const count = result.options.length;
    if (count === 0) return;
    active = Math.max(0, Math.min(count - 1, to));
    void scrollActive();
  }

  async function choose(option: Option | undefined) {
    if (!option) return;
    if (option.kind === 'request') {
      onopenrequest(option.id);
      onclose();
      return;
    }
    if (!option.enabled) return;
    onclose();
    // Let the palette close (and focus return) before the command acts on the app.
    await tick();
    await executeCommand(option.id);
  }

  function onkeydown(e: KeyboardEvent) {
    // The palette's own shortcut closes it (global dispatch skips open modals).
    const modDown = isMac() ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
    if (modDown && !e.altKey && !e.shiftKey && (e.code === 'KeyK' || e.key.toLowerCase() === 'k')) {
      e.preventDefault();
      onclose();
      return;
    }
    const keys: Record<string, () => void> = {
      ArrowDown: () => move(active + 1),
      ArrowUp: () => move(active - 1),
      Home: () => move(0),
      End: () => move(result.options.length - 1),
      Enter: () => void choose(result.options[active]),
    };
    const handler = keys[e.key];
    if (!handler || e.isComposing) return;
    e.preventDefault();
    handler();
  }
</script>

{#if open}
  <Modal title={t('palette-title')} testid="palette" {onclose}>
    <input
      type="text"
      class="query"
      role="combobox"
      aria-label={t('palette-input')}
      placeholder={t('palette-input')}
      aria-expanded={result.options.length > 0}
      aria-controls="{uid}-listbox"
      aria-autocomplete="list"
      aria-activedescendant={result.options.length > 0 ? optionId(active) : undefined}
      autocomplete="off"
      spellcheck="false"
      data-testid="palette-input"
      bind:value={query}
      {onkeydown}
    />
    <p class="count" aria-live="polite" data-testid="palette-count">{t('palette-count', { count: result.total })}</p>
    {#if result.options.length === 0}
      <EmptyState data-testid="palette-empty" message={t('palette-empty')} />
    {/if}
    <ul class="options" id="{uid}-listbox" role="listbox" aria-label={t('palette-results')} bind:this={list}>
      {#each result.options as option, i (`${option.kind}:${option.id}`)}
        {@const disabled = option.kind === 'command' && !option.enabled}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id={optionId(i)}
          role="option"
          class="option"
          class:active={i === active}
          aria-selected={i === active}
          aria-disabled={disabled ? 'true' : undefined}
          data-testid="palette-option"
          data-kind={option.kind}
          data-id={option.id}
          onmousedown={(e) => e.preventDefault()}
          onmousemove={() => (active = i)}
          onclick={() => void choose(option)}
        >
          {#if option.kind === 'request'}
            {#if option.request}
              <span class="method" data-selectable>{option.request.method}</span>
              <span class="label" data-selectable>{option.label}</span>
              <span class="meta" data-selectable>{[...option.request.path, option.request.url].filter(Boolean).join(' · ')}</span>
            {:else}
              <span class="label" data-selectable>{option.label}</span>
              <span class="meta">{t('palette-kind-tab')}</span>
            {/if}
          {:else}
            <span class="label">{option.label}</span>
            {#if option.reason}<span class="meta">{option.reason}</span>{/if}
          {/if}
        </li>
      {/each}
    </ul>
  </Modal>
{/if}

<style>
  .query {
    inline-size: 100%;
    padding: var(--space-4) var(--space-5);
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-md);
    background: var(--color-bg);
    color: var(--color-text);
    font: inherit;
  }
  .count {
    margin: var(--space-3) 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
  }
  .options {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .option {
    display: flex;
    align-items: baseline;
    gap: var(--space-4);
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-sm);
    cursor: default;
  }
  .option.active {
    background: var(--color-palette-selected);
  }
  .option[aria-disabled='true'] .label {
    color: var(--color-text-disabled);
  }
  .method {
    flex: none;
    min-inline-size: calc(var(--space-8) + var(--space-4));
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
    font-weight: var(--font-weight-semibold);
  }
  .label {
    flex: none;
    max-inline-size: 60%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    min-inline-size: 0;
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
