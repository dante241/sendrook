<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import type { KeyValue_Deserialize, KeyValue_Serialize, SecretScope, VariableContext } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { disposeContextMenus, openContextMenu } from '../../native-menu';
  import { secrets } from '../../stores/secrets';
  import { toasts } from '../../stores/toasts';
  import Segmented from '../common/Segmented.svelte';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';

  // Key-value rows (params, headers, form fields): toggle, describe, reorder, add, remove, or edit
  // everything as `key: value` lines. Every change hands the full row list to `onchange`; the rows
  // shown are always the ones passed in, so the owner's draft stays the single source of truth.
  type Field = 'key' | 'value';
  const FIELDS: Field[] = ['key', 'value'];

  let {
    rows,
    label,
    onchange,
    suggest,
    context = null,
    promptColumn = false,
    secretColumn = false,
    secretScope,
    templateField,
  }: {
    rows: KeyValue_Serialize[];
    label: string;
    onchange: (rows: KeyValue_Deserialize[]) => Promise<void> | void;
    /** Completions for a cell; `key` is the row's key (empty while adding). */
    suggest?: (field: Field, key: string, query: string) => string[];
    /** Variables for the template overlay of value cells; none while `null`. */
    context?: VariableContext | null;
    /** Adds a column of checkboxes for the rows' `prompt` flag (variable tables). */
    promptColumn?: boolean;
    /** Adds a column of checkboxes for the rows' `secret` flag; a secret row's value is masked and set or shown through the secret store. */
    secretColumn?: boolean;
    /** Where the secret rows' values live; without it they can be flagged but not set or shown. */
    secretScope?: SecretScope;
    /** The request field the rows are, so the engine's template warnings on a value cell apply. */
    templateField?: 'param' | 'header';
  } = $props();

  let bulk = $state(false);
  let bulkText = $state('');
  /** Bulk text last turned into rows (or produced from them), so it is applied once. */
  let applied = '';

  let open = $state<{ index: number; field: Field; query: string; left: number; top: number; width: number } | null>(null);
  let active = $state(0);
  const items = $derived(open && suggest ? suggest(open.field, rows[open.index]?.key ?? '', open.query) : []);

  let dragFrom = $state<number | null>(null);
  let dropAt = $state<{ index: number; after: boolean } | null>(null);

  let list = $state<HTMLElement>();

  /** What a key/value cell holds while it is being typed in, so its tooltip follows the keystrokes. */
  let typed = $state<Record<string, string>>({});
  const cellKey = (index: number, field: Field) => `${index}:${field}`;

  /** Key of the secret row whose new value is being typed; the value lives only in `secretDraft` until saved. */
  let settingSecret = $state<string | null>(null);
  let secretDraft = $state('');
  /** Values shown by "reveal" (`null`: none set), per scope and key, until the table goes away. */
  let revealed = $state<Record<string, string | null>>({});
  const revealKey = (key: string) => `${JSON.stringify(secretScope ?? null)}\n${key}`;

  onDestroy(disposeContextMenus);

  function out(r: KeyValue_Serialize): KeyValue_Deserialize {
    const { description, ...rest } = r;
    return description ? { ...rest, enabled: r.enabled ?? true, description } : { ...rest, enabled: r.enabled ?? true };
  }

  async function send(next: KeyValue_Serialize[]) {
    await onchange(next.map(out));
  }

  async function setField(index: number, field: Field | 'description', value: string) {
    if (index === rows.length) {
      if (!value) return;
      await send([...rows, { key: field === 'key' ? value : '', value: field === 'value' ? value : '' }]);
      await tick();
      // Keep typing in the row just created rather than in the emptied "add" row.
      list?.querySelectorAll<HTMLInputElement>(`[data-row="${index}"] input[data-field="${field === 'key' ? 'value' : field}"]`)[0]?.focus();
      return;
    }
    const row = rows[index];
    if (!row || (row[field] ?? '') === value) return;
    await send(rows.map((r, i) => (i === index ? { ...r, [field]: value } : r)));
  }

  function toggle(index: number) {
    void send(rows.map((r, i) => (i === index ? { ...r, enabled: !(r.enabled ?? true) } : r)));
  }

  function togglePrompt(index: number) {
    void send(rows.map((r, i) => (i === index ? { ...r, prompt: !r.prompt } : r)));
  }

  /** A row turned secret keeps no value in the file: its value goes to the secret store instead. */
  function toggleSecret(index: number) {
    void send(rows.map((r, i) => (i !== index ? r : r.secret ? { ...r, secret: false } : { ...r, secret: true, value: '' })));
  }

  function startSecret(key: string) {
    secretDraft = '';
    settingSecret = key;
  }

  function stopSecret() {
    secretDraft = '';
    settingSecret = null;
  }

  async function saveSecret(key: string) {
    const value = secretDraft;
    stopSecret();
    if (!secretScope) return;
    try {
      await secrets.set(secretScope, key, value);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  /** Shows the stored value of secret `key` (asked once), or hides it again. */
  async function toggleReveal(key: string) {
    const at = revealKey(key);
    if (at in revealed) {
      delete revealed[at];
      return;
    }
    if (!secretScope) return;
    try {
      revealed[at] = await secrets.reveal(secretScope, key);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  function focusInput(node: HTMLInputElement) {
    node.focus();
  }

  function remove(index: number) {
    void send(rows.filter((_, i) => i !== index));
  }

  function move(from: number, to: number) {
    if (from === to || to < 0 || to >= rows.length) return;
    const next = [...rows];
    const [row] = next.splice(from, 1);
    next.splice(to, 0, row);
    void send(next);
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  function rowMenu(e: MouseEvent, index: number) {
    const r = rows[index];
    // Text cells keep the webview's own cut/copy/paste menu.
    if (!r || (e.target as Element | null)?.closest('input.cell')) return;
    void openContextMenu(e, [
      { id: 'kv-copy-key', label: t('editor-kv-menu-copy-key'), action: () => copy(r.key) },
      { id: 'kv-copy-value', label: t('editor-kv-menu-copy-value'), action: () => copy(r.value) },
      { separator: true },
      {
        id: 'kv-toggle',
        label: t((r.enabled ?? true) ? 'editor-kv-menu-disable' : 'editor-kv-menu-enable'),
        action: () => toggle(index),
      },
      { id: 'kv-move-up', label: t('editor-kv-menu-move-up'), enabled: index > 0, action: () => move(index, index - 1) },
      {
        id: 'kv-move-down',
        label: t('editor-kv-menu-move-down'),
        enabled: index < rows.length - 1,
        action: () => move(index, index + 1),
      },
      { separator: true },
      { id: 'kv-delete', label: t('editor-kv-menu-delete'), action: () => remove(index) },
    ]);
  }

  // ---------------------------------------------------------------- suggestions

  function onInput(index: number, field: Field, el: HTMLInputElement) {
    if (!suggest) return;
    const r = el.getBoundingClientRect();
    open = { index, field, query: el.value, left: r.left, top: r.bottom, width: Math.max(r.width, 192) };
    active = 0;
  }

  function choose(index: number, field: Field, value: string, el: HTMLInputElement | null) {
    if (el) el.value = index === rows.length ? '' : value;
    delete typed[cellKey(index, field)];
    open = null;
    void setField(index, field, value);
  }

  function onKeydown(e: KeyboardEvent, index: number, field: Field) {
    const el = e.currentTarget as HTMLInputElement;
    if (!open || open.index !== index || open.field !== field || items.length === 0) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      active = (active + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length;
    } else if (e.key === 'Enter' || e.key === 'Tab') {
      if (e.key === 'Enter') e.preventDefault();
      choose(index, field, items[active], el);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      open = null;
    }
  }

  // ---------------------------------------------------------------- drag and drop

  function onDragStart(e: DragEvent, index: number) {
    dragFrom = index;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'move';
      e.dataTransfer.setData('text/plain', String(index));
      const row = (e.currentTarget as HTMLElement).closest<HTMLElement>('[data-row]');
      if (row) e.dataTransfer.setDragImage?.(row, 12, 12);
    }
  }

  function onDragOver(e: DragEvent, index: number) {
    if (dragFrom === null) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    dropAt = { index, after: e.clientY > rect.top + rect.height / 2 };
  }

  function onDrop(e: DragEvent, index: number) {
    if (dragFrom === null) return;
    e.preventDefault();
    const after = dropAt?.index === index ? dropAt.after : false;
    let to = after ? index + 1 : index;
    if (dragFrom < to) to -= 1;
    move(dragFrom, to);
    dragFrom = null;
    dropAt = null;
  }

  function onDragEnd() {
    dragFrom = null;
    dropAt = null;
  }

  function onHandleKey(e: KeyboardEvent, index: number) {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return;
    e.preventDefault();
    move(index, index + (e.key === 'ArrowUp' ? -1 : 1));
  }

  // ---------------------------------------------------------------- bulk text

  /**
   * Bulk text has no prompt or secret column: each parsed row takes the flags of the shown row with its
   * key, and a secret row keeps an empty value (its value is in the secret store, never in the text).
   */
  function keepFlags(parsed: KeyValue_Serialize[]): KeyValue_Serialize[] {
    if (!promptColumn && !secretColumn) return parsed;
    const before = new Map(rows.map((r) => [r.key, r]));
    return parsed.map((r) => {
      const old = before.get(r.key);
      let next = r;
      if (promptColumn && old?.prompt !== undefined) next = { ...next, prompt: old.prompt };
      if (secretColumn && old?.secret) next = { ...next, secret: true, value: '' };
      return next;
    });
  }

  async function applyBulk() {
    if (bulkText === applied) return;
    applied = bulkText;
    try {
      const parsed = await ipc.call('request_bulk_from_text', { text: bulkText });
      await send(keepFlags(parsed));
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  async function toggleBulk() {
    try {
      if (bulk) {
        await applyBulk();
        bulk = false;
      } else {
        bulkText = await ipc.call('request_bulk_to_text', { rows: rows.map(out) });
        applied = bulkText;
        bulk = true;
      }
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  const name = (r: KeyValue_Serialize | undefined) => r?.key || t('editor-kv-unnamed');
</script>

{#snippet secretCell(key: string, rowName: string)}
  {@const at = revealKey(key)}
  {@const shown = at in revealed}
  <span class="cell-box secret-box">
    {#if settingSecret === key}
      <input
        type="password"
        class="cell"
        data-testid="kv-secret-input"
        bind:value={secretDraft}
        aria-label={t('secrets-input-label', { name: rowName })}
        autocomplete="off"
        spellcheck="false"
        use:focusInput
        onkeydown={(e) => {
          if (e.key !== 'Enter') return;
          e.preventDefault();
          void saveSecret(key);
        }}
      />
      <button type="button" class="subtle" data-testid="kv-secret-save" onclick={() => saveSecret(key)}>{t('secrets-save')}</button>
      <button type="button" class="subtle" onclick={stopSecret}>{t('secrets-cancel')}</button>
    {:else}
      <span class="masked" class:shown data-testid="kv-secret-value" title={shown ? undefined : t('secrets-masked', { name: rowName })}>
        {#if shown}{revealed[at] ?? t('secrets-not-set')}{:else}•••{/if}
      </span>
      <button
        type="button"
        class="icon"
        data-testid="kv-secret-set"
        aria-label={t('secrets-set-label', { name: rowName })}
        title={t('secrets-set-label', { name: rowName })}
        onclick={() => startSecret(key)}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10.5 2.5l3 3-8 8h-3v-3z" /></svg>
      </button>
      <button
        type="button"
        class="icon"
        data-testid="kv-secret-reveal"
        aria-pressed={shown}
        aria-label={t(shown ? 'secrets-hide-label' : 'secrets-reveal-label', { name: rowName })}
        title={t(shown ? 'secrets-hide-label' : 'secrets-reveal-label', { name: rowName })}
        onclick={() => toggleReveal(key)}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8zM8 6a2 2 0 100 4 2 2 0 000-4z" /></svg>
      </button>
    {/if}
  </span>
{/snippet}

<div class="kv" aria-label={label} role="group" data-testid="kv-table">
  <div class="toolbar tools">
    <h3>{label}</h3>
    <span class="spacer"></span>
    <Segmented
      label={t('editor-kv-mode-label', { table: label })}
      options={[
        { value: 'table', label: t('editor-kv-mode-table'), testid: 'table-toggle' },
        { value: 'bulk', label: t('editor-kv-bulk'), testid: 'bulk-toggle' },
      ]}
      value={bulk ? 'bulk' : 'table'}
      onchange={(next) => (next === 'bulk') !== bulk && toggleBulk()}
    />
  </div>

  {#if bulk}
    <textarea
      data-testid="bulk-text"
      aria-label={t('editor-kv-bulk-label', { table: label })}
      placeholder={t('editor-kv-bulk-hint')}
      spellcheck="false"
      rows={Math.max(4, rows.length + 2)}
      bind:value={bulkText}
      onchange={applyBulk}
    ></textarea>
  {:else}
    <div class="grid" class:prompt={promptColumn} class:secret={secretColumn} role="list" bind:this={list}>
      <div class="row head" aria-hidden="true">
        <span></span><span></span>
        <span>{t('editor-kv-key')}</span>
        <span>{t('editor-kv-value')}</span>
        {#if promptColumn}<span>{t('template-kv-prompt')}</span>{/if}
        {#if secretColumn}<span>{t('secrets-kv-column')}</span>{/if}
        <span>{t('editor-kv-description')}</span>
        <span></span>
      </div>
      {#each [...rows, null] as r, index (index)}
        {@const off = r !== null && r.enabled === false}
        <div
          class="row"
          class:off
          class:dragging={dragFrom === index}
          class:drop-before={dropAt?.index === index && !dropAt.after && dragFrom !== null}
          class:drop-after={dropAt?.index === index && dropAt.after && dragFrom !== null}
          data-row={index}
          data-testid={r ? 'kv-row' : undefined}
          data-key={r ? r.key : undefined}
          role="listitem"
          ondragover={r ? (e) => onDragOver(e, index) : undefined}
          ondrop={r ? (e) => onDrop(e, index) : undefined}
          oncontextmenu={r ? (e) => rowMenu(e, index) : undefined}
        >
          {#if r}
            <button
              type="button"
              class="icon handle"
              draggable="true"
              data-testid="kv-drag-handle"
              aria-label={t('editor-kv-drag', { name: name(r) })}
              title={t('editor-kv-drag', { name: name(r) })}
              ondragstart={(e) => onDragStart(e, index)}
              ondragend={onDragEnd}
              onkeydown={(e) => onHandleKey(e, index)}
            >
              <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6 4h.01M10 4h.01M6 8h.01M10 8h.01M6 12h.01M10 12h.01" stroke-width="2.25" /></svg>
            </button>
            <input
              type="checkbox"
              data-testid="kv-toggle"
              checked={r.enabled ?? true}
              aria-label={t('editor-kv-enabled', { name: name(r) })}
              onchange={() => toggle(index)}
            />
          {:else}
            <span></span><span></span>
          {/if}
          {#each FIELDS as field (field)}
            {@const expanded = open?.index === index && open.field === field && items.length > 0}
            {#if r && field === 'value' && secretColumn && r.secret}
              {@render secretCell(r.key, name(r))}
            {:else}
              <span class="cell-box">
                <input
                  class="cell"
                  data-field={field}
                  value={r ? r[field] : ''}
                  title={(typed[cellKey(index, field)] ?? r?.[field]) || undefined}
                  placeholder={r ? '' : t(field === 'key' ? 'editor-kv-new-key' : 'editor-kv-new-value')}
                  aria-label={t(field === 'key' ? 'editor-kv-key' : 'editor-kv-value')}
                  spellcheck="false"
                  autocomplete="off"
                  role={suggest ? 'combobox' : undefined}
                  aria-autocomplete={suggest ? 'list' : undefined}
                  aria-expanded={suggest ? expanded : undefined}
                  oninput={(e) => {
                    typed[cellKey(index, field)] = e.currentTarget.value;
                    onInput(index, field, e.currentTarget);
                  }}
                  onchange={(e) => {
                    const value = e.currentTarget.value;
                    delete typed[cellKey(index, field)];
                    if (!r) e.currentTarget.value = '';
                    void setField(index, field, value);
                  }}
                  onkeydown={(e) => onKeydown(e, index, field)}
                  onblur={() => {
                    delete typed[cellKey(index, field)];
                    if (open?.index === index && open.field === field) open = null;
                  }}
                />
                {#if r && field === 'value' && context}
                  <TemplateOverlay
                    value={typed[cellKey(index, field)] ?? r.value}
                    {context}
                    field={templateField ? { type: templateField, index, part: 'value' } : null}
                  />
                {/if}
              </span>
            {/if}
          {/each}
          {#if promptColumn}
            {#if r}
              <input
                type="checkbox"
                data-testid="kv-prompt"
                checked={Boolean(r.prompt)}
                aria-label={t('template-kv-prompt-label', { name: name(r) })}
                title={t('template-kv-prompt-label', { name: name(r) })}
                onchange={() => togglePrompt(index)}
              />
            {:else}
              <span></span>
            {/if}
          {/if}
          {#if secretColumn}
            {#if r}
              <input
                type="checkbox"
                data-testid="kv-secret"
                checked={Boolean(r.secret)}
                aria-label={t('secrets-kv-label', { name: name(r) })}
                title={t('secrets-kv-label', { name: name(r) })}
                onchange={() => toggleSecret(index)}
              />
            {:else}
              <span></span>
            {/if}
          {/if}
          {#if r}
            <input
              class="cell"
              data-field="description"
              data-testid="kv-description"
              value={r.description ?? ''}
              placeholder={t('editor-kv-description')}
              aria-label={t('editor-kv-description')}
              spellcheck="false"
              autocomplete="off"
              onchange={(e) => setField(index, 'description', e.currentTarget.value)}
            />
            <button
              type="button"
              class="icon remove"
              aria-label={t('editor-kv-remove', { name: name(r) })}
              title={t('editor-kv-remove', { name: name(r) })}
              onclick={() => remove(index)}
            >
              <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 4.5l7 7M11.5 4.5l-7 7" /></svg>
            </button>
          {:else}
            <span></span><span></span>
          {/if}
        </div>
      {/each}
    </div>
  {/if}

  {#if open && items.length > 0}
    {@const at = open}
    <ul class="suggest" role="listbox" aria-label={t('editor-suggestions')} style:left="{at.left}px" style:top="{at.top}px" style:min-inline-size="{at.width}px">
      {#each items as item, i (item)}
        <li
          role="option"
          aria-selected={i === active}
          data-testid="header-suggest-item"
          onmousedown={(e) => {
            e.preventDefault();
            const input = list?.querySelector<HTMLInputElement>(`[data-row="${at.index}"] input[data-field="${at.field}"]`) ?? null;
            choose(at.index, at.field, item, input);
          }}
        >
          {item}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .kv {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  /* The panel already pads the table; the header row keeps only the toolbar's block rhythm. */
  .tools {
    padding-inline: 0;
  }
  h3 {
    margin: 0;
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
  }
  /* An open list, not a boxed spreadsheet: rows split by hairlines, cells show a field only on hover/focus. */
  .grid {
    display: flex;
    flex-direction: column;
  }
  .row {
    position: relative;
    display: grid;
    grid-template-columns:
      var(--space-7) var(--size-control) minmax(calc(var(--space-8) * 3.5), 1fr) minmax(calc(var(--space-8) * 4), 1.5fr)
      minmax(calc(var(--space-8) * 3), 1fr) var(--size-control);
    align-items: center;
    min-block-size: calc(var(--size-control) + var(--space-2));
    border-block-end: var(--border-width) solid var(--color-border);
  }
  /* One narrow checkbox column per flag shown (prompt, secret), between the value and the description. */
  .grid.prompt .row,
  .grid.secret .row {
    grid-template-columns:
      var(--space-7) var(--size-control) minmax(calc(var(--space-8) * 3.5), 1fr) minmax(calc(var(--space-8) * 4), 1.5fr)
      var(--size-control) minmax(calc(var(--space-8) * 3), 1fr) var(--size-control);
  }
  .grid.prompt.secret .row {
    grid-template-columns:
      var(--space-7) var(--size-control) minmax(calc(var(--space-8) * 3.5), 1fr) minmax(calc(var(--space-8) * 4), 1.5fr)
      var(--size-control) var(--size-control) minmax(calc(var(--space-8) * 3), 1fr) var(--size-control);
  }
  .row.head {
    min-block-size: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
    font-weight: var(--font-weight-medium);
  }
  .row.head span {
    padding: var(--space-2) var(--space-4);
  }
  /* A key/value cell and, for values, its template overlay share one box. */
  .cell-box {
    position: relative;
    display: flex;
    min-inline-size: 0;
    font-family: var(--editor-font);
    font-size: var(--font-size-chrome);
  }
  /* A secret value is never a text field: a mask (or the revealed value) with set/reveal buttons. */
  .secret-box {
    align-items: center;
    gap: var(--space-1);
  }
  .masked {
    flex: 1;
    min-inline-size: 0;
    padding-inline: var(--space-3);
    overflow: hidden;
    color: var(--color-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .masked.shown {
    color: var(--color-text);
    user-select: text;
  }
  /* A transparent border keeps the text where a bordered control (and the template overlay) puts it. */
  .row input.cell {
    flex: 1;
    min-inline-size: 0;
    border-color: transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    font-family: var(--editor-font);
    font-size: var(--font-size-chrome);
    text-overflow: ellipsis;
  }
  .row input.cell:hover {
    background: var(--color-surface-2);
  }
  .row input.cell:focus-visible {
    outline-offset: calc(var(--border-width) * -2);
  }
  .row input[type='checkbox'] {
    justify-self: center;
    margin: 0;
    accent-color: var(--color-accent);
  }
  .row.off input.cell {
    color: var(--color-text-muted);
    text-decoration: line-through;
    text-decoration-color: color-mix(in oklch, var(--color-text-muted), transparent 50%);
  }
  .row.off input[data-field='description'] {
    text-decoration: none;
  }
  /* The handle is the one place a row can be grabbed, so it keeps the grab cursor. */
  .handle {
    inline-size: var(--space-7);
    cursor: grab;
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease-out);
  }
  .row:hover .handle,
  .handle:focus-visible {
    opacity: 1;
  }
  .remove {
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease-out);
  }
  .row:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }
  .row.dragging {
    opacity: 0.45;
  }
  .row.drop-before {
    box-shadow: inset 0 var(--space-1) 0 var(--color-accent);
  }
  .row.drop-after::after {
    content: '';
    position: absolute;
    inset-inline: 0;
    inset-block-end: 0;
    block-size: var(--space-1);
    background: var(--color-accent);
  }
  textarea {
    font-family: var(--editor-font);
    font-size: var(--font-size-chrome);
    resize: vertical;
  }
  .suggest {
    position: fixed;
    z-index: var(--z-dropdown);
    margin: var(--space-1) 0 0;
    padding: var(--space-2);
    max-block-size: calc(var(--space-8) * 8);
    overflow-y: auto;
    list-style: none;
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-popover);
    font-family: var(--editor-font);
    font-size: var(--font-size-chrome);
  }
  .suggest li {
    padding: var(--space-2) var(--space-4);
    border-radius: var(--radius-sm);
  }
  .suggest li[aria-selected='true'],
  .suggest li:hover {
    background: var(--color-selection);
  }
  @media (hover: none) {
    .handle,
    .remove {
      opacity: 1;
    }
  }
</style>
