<script lang="ts">
  import { tick } from 'svelte';
  import type { KeyValue_Deserialize, KeyValue_Serialize } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';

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
  }: {
    rows: KeyValue_Serialize[];
    label: string;
    onchange: (rows: KeyValue_Deserialize[]) => Promise<void> | void;
    /** Completions for a cell; `key` is the row's key (empty while adding). */
    suggest?: (field: Field, key: string, query: string) => string[];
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

  // ---------------------------------------------------------------- suggestions

  function onInput(index: number, field: Field, el: HTMLInputElement) {
    if (!suggest) return;
    const r = el.getBoundingClientRect();
    open = { index, field, query: el.value, left: r.left, top: r.bottom, width: Math.max(r.width, 192) };
    active = 0;
  }

  function choose(index: number, field: Field, value: string, el: HTMLInputElement | null) {
    if (el) el.value = index === rows.length ? '' : value;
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

  async function applyBulk() {
    if (bulkText === applied) return;
    applied = bulkText;
    try {
      const parsed = await ipc.call('request_bulk_from_text', { text: bulkText });
      await send(parsed);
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

<div class="kv" aria-label={label} role="group">
  <div class="tools">
    <h3>{label}</h3>
    <button type="button" class="link" data-testid="bulk-toggle" aria-pressed={bulk} onclick={toggleBulk}>
      {bulk ? t('editor-kv-table') : t('editor-kv-bulk')}
    </button>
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
    <div class="grid" role="list" bind:this={list}>
      <div class="row head" aria-hidden="true">
        <span></span><span></span>
        <span>{t('editor-kv-key')}</span>
        <span>{t('editor-kv-value')}</span>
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
            <input
              class="cell"
              data-field={field}
              value={r ? r[field] : ''}
              placeholder={r ? '' : t(field === 'key' ? 'editor-kv-new-key' : 'editor-kv-new-value')}
              aria-label={t(field === 'key' ? 'editor-kv-key' : 'editor-kv-value')}
              spellcheck="false"
              autocomplete="off"
              role={suggest ? 'combobox' : undefined}
              aria-autocomplete={suggest ? 'list' : undefined}
              aria-expanded={suggest ? expanded : undefined}
              oninput={(e) => onInput(index, field, e.currentTarget)}
              onchange={(e) => {
                const value = e.currentTarget.value;
                if (!r) e.currentTarget.value = '';
                void setField(index, field, value);
              }}
              onkeydown={(e) => onKeydown(e, index, field)}
              onblur={() => {
                if (open?.index === index && open.field === field) open = null;
              }}
            />
          {/each}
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
    gap: 0.25rem;
  }
  .tools {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-block-size: 1.75rem;
  }
  h3 {
    margin: 0;
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .tools button {
    font-size: 0.8125rem;
  }
  .grid {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
  }
  .row {
    display: grid;
    grid-template-columns: 1.5rem 1.75rem minmax(7rem, 1fr) minmax(8rem, 1.5fr) minmax(6rem, 1fr) 1.75rem;
    align-items: center;
    border-block-start: 1px solid var(--border);
    background: var(--bg);
  }
  .row:first-child {
    border-block-start: none;
  }
  .row.head {
    background: var(--surface);
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 500;
  }
  .row.head span {
    padding: 0.25rem 0.5rem;
  }
  .row input.cell {
    min-inline-size: 0;
    border: none;
    border-inline-start: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    font-family: var(--editor-font);
    font-size: 0.8125rem;
  }
  .row input.cell:focus-visible {
    outline-offset: -2px;
  }
  .row input[type='checkbox'] {
    justify-self: center;
    margin: 0;
    accent-color: var(--accent);
  }
  .row.off input.cell {
    color: var(--text-muted);
    text-decoration: line-through;
    text-decoration-color: color-mix(in oklch, var(--text-muted), transparent 50%);
  }
  .row.off input[data-field='description'] {
    text-decoration: none;
  }
  .handle {
    inline-size: 1.5rem;
    cursor: grab;
    opacity: 0;
    transition: opacity 150ms var(--ease-out);
  }
  .row:hover .handle,
  .handle:focus-visible {
    opacity: 1;
  }
  .remove {
    opacity: 0;
    transition: opacity 150ms var(--ease-out);
  }
  .row:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }
  .row.dragging {
    opacity: 0.45;
  }
  .row.drop-before {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .row.drop-after {
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  textarea {
    font-family: var(--editor-font);
    font-size: 0.8125rem;
    resize: vertical;
  }
  .suggest {
    position: fixed;
    z-index: var(--z-modal);
    margin: 0.125rem 0 0;
    padding: 0.25rem;
    max-block-size: 16rem;
    overflow-y: auto;
    list-style: none;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 0.25rem 0.5rem oklch(0.2 0.01 250 / 0.12);
    font-family: var(--editor-font);
    font-size: 0.8125rem;
  }
  .suggest li {
    padding: 0.25rem 0.5rem;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .suggest li[aria-selected='true'],
  .suggest li:hover {
    background: var(--selection);
  }
  @media (hover: none) {
    .handle,
    .remove {
      opacity: 1;
    }
  }
</style>
