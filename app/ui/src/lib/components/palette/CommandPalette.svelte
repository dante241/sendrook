<script lang="ts">
  import { tick } from 'svelte';
  import type { EnvironmentSnapshot, TemplateInfo } from '../../bindings';
  import { commandList, executeCommand, type CommandId } from '../../commands';
  import { currentLang, t } from '../../i18n';
  import { paletteMode, searchEnvironments, searchPalette, searchTemplates, type PaletteEnv, type PaletteRequest } from '../../palette-search';
  import { bindingLabel, effectiveBindings, isMac, type Overrides } from '../../shortcuts';
  import { env } from '../../stores/env';
  import { requestKindOf, workspace } from '../../stores/workspace';
  import Empty from '../../ui/Empty.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Kbd from '../../ui/Kbd.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import { holdModal, reachable } from '../../ui/modal';
  import { sortedEnvironments } from '../env/sorted';

  // Command palette: a combobox over requests and catalog commands, grouped, with `>` for commands only
  // and `@` for environments. Searching is local (no IPC per key). Enter opens a request, runs a command
  // (after the palette closed and handed focus back), selects an environment or builds a request from a
  // template; Mod+Enter on a request opens it and sends it. With `snippets` it lists only those, to choose one.
  let {
    open,
    query = $bindable(''),
    requests,
    environments = null,
    overrides = {},
    templates = [],
    snippets = null,
    onopenrequest,
    ontemplate,
    onsnippet,
    onclose,
  }: {
    open: boolean;
    /** The text in the field; set it before opening to start in a mode (`@`). */
    query?: string;
    requests: PaletteRequest[];
    /** The workspace's environments and the active one, listed in `@` mode. */
    environments?: EnvironmentSnapshot | null;
    /** The user's shortcut overrides, for the keys shown beside commands. */
    overrides?: Overrides;
    /** Request templates, found by name under Templates. */
    templates?: TemplateInfo[];
    /** Snippets to choose one from, in place of everything else; `null` when not choosing. */
    snippets?: TemplateInfo[] | null;
    onopenrequest: (id: string) => void;
    /** A request template was chosen: build a request from it. */
    ontemplate?: (path: string) => void;
    /** A snippet was chosen while choosing one. */
    onsnippet?: (path: string) => void;
    onclose: () => void;
  } = $props();

  type Option =
    | { kind: 'request'; id: string; label: string; request: PaletteRequest }
    | { kind: 'template'; id: string; label: string; template: TemplateInfo }
    | { kind: 'snippet'; id: string; label: string; template: TemplateInfo }
    | { kind: 'command'; id: CommandId; label: string; enabled: boolean; reason?: string; keys?: string }
    | { kind: 'env'; id: string; label: string; env: PaletteEnv; current: boolean };

  const uid = $props.id();
  let active = $state(0);
  let list = $state<HTMLElement>();

  const result = $derived.by((): { groups: { key: string; options: Option[] }[]; total: number } => {
    const { mode, text } = paletteMode(query);
    if (snippets) {
      const found = searchTemplates(query.trim(), snippets);
      const options: Option[] = found.map((s) => ({ kind: 'snippet', id: s.path, label: s.name, template: s }));
      return { groups: [{ key: 'editor-snippet-pick-group', options }], total: found.length };
    }
    if (mode === 'env') {
      const current = environments?.active ?? null;
      const envs: PaletteEnv[] = [
        { id: null, name: t('palette-env-none') },
        ...sortedEnvironments(environments?.environments ?? [], currentLang()).map((e) => ({ id: e.id, name: e.name })),
      ];
      const found = searchEnvironments(text, envs);
      const options: Option[] = found.map((e) => ({ kind: 'env', id: e.id ?? '', label: e.name, env: e, current: e.id === current }));
      return { groups: [{ key: 'palette-group-environments', options }], total: found.length };
    }
    const bindings = effectiveBindings(overrides);
    const commands = commandList().map((c) => ({ ...c, label: t(c.labelKey) }));
    const found = searchPalette(query, requests, commands, 50, templates);
    const reqs: Option[] = [];
    const tpls: Option[] = [];
    const cmds: Option[] = [];
    for (const item of found.items) {
      if (item.kind === 'request') {
        reqs.push({ kind: 'request', id: item.request.id, label: item.request.name, request: item.request });
        continue;
      }
      if (item.kind === 'template') {
        tpls.push({ kind: 'template', id: item.template.path, label: item.template.name, template: item.template });
        continue;
      }
      const command = commands.find((c) => c.id === item.command.id)!;
      const state = command.available();
      const reason = !state.enabled && state.reasonKey ? t(state.reasonKey) : undefined;
      const first = bindings.get(command.id)?.[0];
      cmds.push({ kind: 'command', id: command.id, label: command.label, enabled: state.enabled, reason, keys: first && bindingLabel(first) });
    }
    const groups = [
      { key: 'palette-group-requests', options: reqs },
      { key: 'palette-group-templates', options: tpls },
      { key: 'palette-group-commands', options: cmds },
    ].filter((g) => g.options.length > 0);
    return { groups, total: found.total };
  });

  /** Every option in display order: keyboard moves and indexes follow it. */
  const options = $derived(result.groups.flatMap((g) => g.options));
  const optionId = (i: number) => `${uid}-option-${i}`;
  const sendKeys = bindingLabel({ key: 'Enter', code: 'Enter', mod_key: true, alt: false, shift: false });
  /** A request's URL as its row shows it: the path, without a leading `{{base}}` variable. */
  const shownUrl = (url: string) => url.replace(/^\{\{[^{}]+\}\}(?=\/)/, '');

  $effect(() => {
    void query;
    active = 0;
  });

  $effect(() => {
    if (open) return;
    query = '';
  });

  /** Runs the panel as a modal; focus goes back to the opener, or into the window when it is gone. */
  function modal(box: HTMLElement) {
    const release = holdModal(box.parentElement!, box, () => onclose());
    return () => {
      release();
      const at = document.activeElement;
      if (at && at !== document.body && !box.contains(at)) return;
      const chrome = document.querySelector<HTMLElement>('[data-testid="window"]');
      if (chrome) (reachable(chrome)[0] ?? chrome).focus();
    };
  }

  async function scrollActive() {
    await tick();
    list?.querySelector(`#${CSS.escape(optionId(active))}`)?.scrollIntoView({ block: 'nearest' });
  }

  function move(to: number) {
    const count = options.length;
    if (count === 0) return;
    active = Math.max(0, Math.min(count - 1, to));
    void scrollActive();
  }

  async function choose(option: Option | undefined, send = false) {
    if (!option) return;
    if (option.kind === 'request') {
      onopenrequest(option.id);
      onclose();
      if (!send) return;
      await tick();
      await executeCommand('send');
      return;
    }
    if (option.kind === 'env') {
      onclose();
      await env.select(option.env.id);
      return;
    }
    if (option.kind === 'template') {
      onclose();
      ontemplate?.(option.id);
      return;
    }
    if (option.kind === 'snippet') {
      onsnippet?.(option.id);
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
      End: () => move(options.length - 1),
      Enter: () => void choose(options[active], modDown && !e.altKey && !e.shiftKey),
    };
    const handler = keys[e.key];
    if (!handler || e.isComposing) return;
    e.preventDefault();
    handler();
  }
</script>

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="dim-win layer" onclick={(e) => e.target === e.currentTarget && onclose()}>
    <div class="panel" role="dialog" aria-modal="true" aria-label={t('palette-title')} data-testid="palette" tabindex="-1" {@attach modal}>
      <label class="query">
        <Icon name="search" size={20} />
        <input
          type="text"
          role="combobox"
          aria-label={t('palette-input')}
          placeholder={t('palette-input')}
          aria-expanded={options.length > 0}
          aria-controls="{uid}-listbox"
          aria-autocomplete="list"
          aria-activedescendant={options.length > 0 ? optionId(active) : undefined}
          autocomplete="off"
          spellcheck="false"
          data-testid="palette-input"
          bind:value={query}
          {onkeydown}
        />
      </label>
      <div class="results">
        {#if options.length === 0}
          <Empty data-testid="palette-empty"><b>{t('palette-empty')}</b><span>{t('palette-empty-hint')}</span></Empty>
        {/if}
        <div class="list" id="{uid}-listbox" role="listbox" aria-label={t('palette-results')} bind:this={list}>
          {#each result.groups as group (group.key)}
            {@const offset = options.indexOf(group.options[0])}
            <div role="group" aria-labelledby="{uid}-{group.key}">
              <div class="sec" id="{uid}-{group.key}">{t(group.key)}</div>
              {#each group.options as option, j (`${option.kind}:${option.id}`)}
                {@const i = offset + j}
                {@const disabled = option.kind === 'command' && !option.enabled}
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <div
                  id={optionId(i)}
                  role="option"
                  class={['row', option.kind, i === active && 'on']}
                  aria-selected={i === active}
                  aria-disabled={disabled ? 'true' : undefined}
                  tabindex="-1"
                  data-testid="palette-row"
                  data-kind={option.kind}
                  data-id={option.id}
                  onmousedown={(e) => e.preventDefault()}
                  onmousemove={() => (active = i)}
                  onclick={() => void choose(option)}
                >
                  {#if option.kind === 'request'}
                    <MethodBadge method={option.request.method} kind={requestKindOf($workspace.tree, option.request.id)} />
                    <span class="name">
                      <span class="label" data-selectable>{option.label}</span>
                      {#if option.request.url}<span class="meta" data-selectable>{shownUrl(option.request.url)}</span>{/if}
                    </span>
                    <span class="meta folder" data-selectable>{option.request.path.join(' / ')}</span>
                  {:else if option.kind === 'template'}
                    <MethodBadge method={option.template.method ?? ''} kind={option.template.request_kind ?? undefined} />
                    <span class="name">
                      <span class="label" data-selectable>{option.label}</span>
                      {#if option.template.url}<span class="meta" data-selectable>{shownUrl(option.template.url)}</span>{/if}
                    </span>
                  {:else if option.kind === 'snippet'}
                    <span class="name">
                      <span class="label" data-selectable>{option.label}</span>
                      {#if option.template.description}<span class="meta" data-selectable>{option.template.description}</span>{/if}
                    </span>
                  {:else if option.kind === 'command'}
                    <span class="label">{option.label}</span>
                    {#if option.reason}<span class="meta">{option.reason}</span>{/if}
                    {#if option.keys}<span class="keys"><Kbd>{option.keys}</Kbd></span>{/if}
                  {:else}
                    <span class="label">{option.label}</span>
                    {#if option.current}<span class="keys"><Icon name="check" size={12} label={t('palette-env-current')} /></span>{/if}
                  {/if}
                </div>
              {/each}
            </div>
          {/each}
        </div>
      </div>
      <div class="bar bot hints">
        <span>{t('palette-hint-move')}</span>
        <span>{t('palette-hint-open')}</span>
        <span>{t('palette-hint-send', { keys: sendKeys })}</span>
        <span class="sp"></span>
        <span class="sr" aria-live="polite" data-testid="palette-count">{t('palette-count', { count: result.total })}</span>
        <span>{t('palette-hint-modes')}</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .layer {
    position: fixed;
    z-index: var(--z-sheet);
  }
  .panel {
    position: absolute;
    top: calc(var(--s8) * 3.5 - var(--s05));
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    width: calc(var(--s8) * 20);
    max-width: calc(100% - var(--s8));
    max-height: calc(100% - var(--s8) * 4.5);
    overflow: hidden;
    border-radius: var(--r-card);
    background: var(--bg-sidebar);
    backdrop-filter: blur(calc(var(--s8) * 1.25)) saturate(180%);
    -webkit-backdrop-filter: blur(calc(var(--s8) * 1.25)) saturate(180%);
    box-shadow: var(--sh-spotlight);
    color: var(--fg);
  }
  .query {
    flex: none;
    display: flex;
    align-items: center;
    gap: calc(var(--s1) * 2.5);
    height: calc(var(--s1) * 12.5);
    padding: 0 var(--s4);
    color: var(--fg-2);
  }
  .query input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--fg);
    font: inherit;
    font-size: var(--s5);
    font-weight: var(--fw-light);
  }
  .query input:focus-visible {
    box-shadow: none;
  }
  .results {
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: var(--s15) var(--s15) var(--s2);
    border-top: var(--hairline) solid var(--sep);
  }
  .list {
    display: flex;
    flex-direction: column;
  }
  .sec {
    padding: var(--s15) calc(var(--s1) * 2.5) calc(var(--s1) * 0.75);
  }
  .row {
    gap: calc(var(--s1) * 2.5);
  }
  .request,
  .template,
  .snippet {
    height: calc(var(--s1) * 9);
  }
  .name {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: var(--lh-title);
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .request .label,
  .template .label,
  .snippet .label {
    font-weight: var(--fw-medium);
  }
  .meta {
    min-width: 0;
    overflow: hidden;
    color: var(--fg-2);
    font-size: var(--fs-small);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .folder,
  .keys {
    margin-left: auto;
    flex: none;
  }
  [aria-disabled='true'] .label {
    color: var(--fg-3);
  }
  .hints {
    flex: none;
    gap: calc(var(--s1) * 3.5);
    padding: 0 var(--s4);
  }
</style>
