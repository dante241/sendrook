<script lang="ts">
  import { onDestroy, tick, type Snippet } from 'svelte';
  import { get } from 'svelte/store';
  import type { KeyValue_Deserialize, KeyValue_Serialize, SecretScope, VariableContext } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { disposeContextMenus, openContextMenu, type MenuEntry } from '../../native-menu';
  import { secrets } from '../../stores/secrets';
  import { askTemplateName, snippets } from '../../stores/templates';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Menu from '../../ui/Menu.svelte';
  import Table from '../../ui/Table.svelte';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';

  // Key-value rows (params, headers, form fields) as one table: toggle, describe, reorder, add,
  // remove, or edit everything as `key: value` lines (the Bulk Edit link on the add row). Every
  // change hands the full row list to `onchange`; the rows shown are always the ones passed in, so
  // the owner's draft stays the single source of truth. With `from` the table gains a From column
  // (`from` is the text of the own rows) and drops the Description column until a row has a
  // description (or one is added from the row menu); `beforeRows` and `extraRows` add read-only
  // `<tbody>` groups before and after the own rows, whose rows follow the columns toggle, key, value,
  // description (when shown), From.
  type Field = 'key' | 'value';
  const FIELDS: Field[] = ['key', 'value'];

  let {
    rows,
    label,
    onchange,
    suggest,
    suggestHint,
    context = null,
    promptColumn = false,
    secretColumn = false,
    secretScope,
    templateField,
    from,
    keyLabel,
    addLabel,
    beforeRows,
    extraRows,
    oninsertsnippet,
  }: {
    rows: KeyValue_Serialize[];
    label: string;
    onchange: (rows: KeyValue_Deserialize[]) => Promise<void> | void;
    /** Completions for a cell; `key` is the row's key (empty while adding). */
    suggest?: (field: Field, key: string, query: string) => string[];
    /** Typical value shown beside suggestion `label` (a header's usual value), if any. */
    suggestHint?: (field: Field, label: string) => string | undefined;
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
    /** Text of the From column for these rows (the column is shown only with it). */
    from?: string;
    /** Heading of the key column (`Key` when not given). */
    keyLabel?: string;
    /** What the add row's key cell reads before anything is typed (`Add key` when not given). */
    addLabel?: string;
    /** Further `<tbody>` groups (inherited rows) shown before the own rows; given whether the Description column shows. */
    beforeRows?: Snippet<[boolean]>;
    /** Further `<tbody>` groups (automatic rows) shown after the own rows; given whether the Description column shows. */
    extraRows?: Snippet<[boolean]>;
    /** Gives the row menu and the table's empty area the header snippet entries (save the rows on as a
     *  snippet, insert one); called with the path of the snippet to insert. */
    oninsertsnippet?: (path: string) => Promise<void> | void;
  } = $props();

  /** Set from the row menu: shows the Description column of a table with a From column. */
  let describing = $state(false);
  const describe = $derived(from === undefined || describing || rows.some((r) => r.description));

  const uid = $props.id();

  let bulk = $state(false);
  let bulkText = $state('');
  /** Bulk text last turned into rows (or produced from them), so it is applied once. */
  let applied = '';

  let open = $state<{ index: number; field: Field; query: string; left: number; top: number; width: number } | null>(null);
  let active = $state(0);
  const items = $derived(open && suggest ? suggest(open.field, rows[open.index]?.key ?? '', open.query) : []);
  const menuItems = $derived(
    items.map((label, i) => ({ id: `${uid}-suggest-${i}`, label, hint: open ? suggestHint?.(open.field, label) : undefined, testid: 'header-suggest-item' })),
  );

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
      notify.error(errorInfo(e));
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
      notify.error(errorInfo(e));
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
      notify.error(errorInfo(e));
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
      ...(describe ? [] : [{ id: 'kv-describe', label: t('editor-kv-menu-describe'), action: () => (describing = true) }]),
      { id: 'kv-delete', label: t('editor-kv-menu-delete'), action: () => remove(index) },
      ...(oninsertsnippet ? [{ separator: true } as const, ...snippetEntries(oninsertsnippet)] : []),
    ]);
  }

  /** Save the rows that are on as a snippet; insert a snippet that has headers (a disabled placeholder without one). */
  function snippetEntries(insert: (path: string) => Promise<void> | void): MenuEntry[] {
    const on = rows.filter((r) => r.enabled ?? true).map(out);
    const found = get(snippets).filter((s) => s.headers > 0);
    return [
      {
        id: 'kv-save-snippet',
        label: t('editor-kv-menu-save-snippet'),
        enabled: on.length > 0,
        action: () => askTemplateName({ kind: 'snippet', headers: on, body: null }),
      },
      {
        id: 'kv-insert-snippet',
        label: t('editor-kv-menu-insert-snippet'),
        items:
          found.length > 0
            ? found.map((s) => ({ id: `kv-insert-snippet:${s.path}`, label: s.name, action: () => insert(s.path) }))
            : [{ id: 'kv-insert-snippet-none', label: t('editor-kv-menu-insert-snippet-none'), enabled: false, action: () => {} }],
      },
    ];
  }

  /** Right-click on the table outside a row and a text field: the snippet entries. */
  function tableMenu(e: MouseEvent) {
    if (!oninsertsnippet || e.defaultPrevented || (e.target as Element | null)?.closest('input, textarea')) return;
    void openContextMenu(e, snippetEntries(oninsertsnippet));
  }

  // Rows stripe in the order they show, across the inherited, own, automatic and add groups (a
  // per-group `nth-child` would restart the stripes in each `<tbody>`).
  $effect(() => {
    const table = list?.closest('table');
    if (!table) return;
    const restripe = () =>
      table.querySelectorAll(':scope > tbody > tr').forEach((tr, i) => tr.classList.toggle('alt', i % 2 === 1));
    restripe();
    const watch = new MutationObserver(restripe);
    watch.observe(table, { childList: true, subtree: true });
    return () => watch.disconnect();
  });

  // ---------------------------------------------------------------- suggestions

  function onInput(index: number, field: Field, el: HTMLInputElement) {
    if (!suggest) return;
    // Anchored under the cell, as wide as it (at least a menu's width).
    const r = (el.closest('td') ?? el).getBoundingClientRect();
    open = { index, field, query: el.value, left: r.left, top: r.bottom, width: Math.max(r.width, 300) };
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
      notify.error(errorInfo(e));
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
      notify.error(errorInfo(e));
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
      <Button size="sm" testid="kv-secret-save" onclick={() => saveSecret(key)}>{t('secrets-save')}</Button>
      <Button size="sm" onclick={stopSecret}>{t('secrets-cancel')}</Button>
    {:else}
      <span class="masked" class:shown data-testid="kv-secret-value" title={shown ? undefined : t('secrets-masked', { name: rowName })}>
        {#if shown}{revealed[at] ?? t('secrets-not-set')}{:else}•••{/if}
      </span>
      <button
        type="button"
        class="ib"
        data-testid="kv-secret-set"
        aria-label={t('secrets-set-label', { name: rowName })}
        title={t('secrets-set-label', { name: rowName })}
        onclick={() => startSecret(key)}
      >
        <Icon name="pencil" size={13} />
      </button>
      <button
        type="button"
        class="ib"
        data-testid="kv-secret-reveal"
        aria-pressed={shown}
        aria-label={t(shown ? 'secrets-hide-label' : 'secrets-reveal-label', { name: rowName })}
        title={t(shown ? 'secrets-hide-label' : 'secrets-reveal-label', { name: rowName })}
        onclick={() => toggleReveal(key)}
      >
        <Icon name={shown ? 'eye-off' : 'eye'} size={13} />
      </button>
    {/if}
  </span>
{/snippet}

<div class="kv" class:bulk aria-label={label} role="group" data-testid="kv-table" oncontextmenu={tableMenu}>
  {#if bulk}
    <textarea
      class="input"
      data-testid="bulk-text"
      aria-label={t('editor-kv-bulk-label', { table: label })}
      placeholder={t('editor-kv-bulk-hint')}
      spellcheck="false"
      rows={Math.max(4, rows.length + 2)}
      bind:value={bulkText}
      onchange={applyBulk}
    ></textarea>
  {:else}
    <Table stripes="marked" aria-label={label}>
      <thead>
        <tr>
          <th class="cc"></th>
          <th>{keyLabel ?? t('editor-kv-key')}</th>
          <th>{t('editor-kv-value')}</th>
          {#if promptColumn}<th class="cc">{t('template-kv-prompt')}</th>{/if}
          {#if secretColumn}<th class="cc">{t('secrets-kv-column')}</th>{/if}
          {#if describe}<th>{t('editor-kv-description')}</th>{/if}
          {#if from !== undefined}<th class="from">{t('editor-from')}</th>{/if}
        </tr>
      </thead>
      {@render beforeRows?.(describe)}
      <tbody bind:this={list}>
        {#each rows as r, index (index)}
          {@render row(r, index)}
        {/each}
      </tbody>
      {@render extraRows?.(describe)}
      <tbody>
        {@render row(null, rows.length)}
      </tbody>
    </Table>
  {/if}

  <!-- Over the add row's last cell while the table shows, under the text while editing it. -->
  <div class="foot">
    {#if bulk}
      <Button variant="link" size="sm" testid="table-toggle" onclick={toggleBulk}>{t('editor-kv-mode-table')}</Button>
    {:else}
      <Button variant="link" size="sm" testid="bulk-toggle" onclick={toggleBulk}>{t('editor-kv-bulk')}</Button>
    {/if}
  </div>

  {#if open && menuItems.length > 0}
    {@const at = open}
    <div class="suggest" style:left="{at.left}px" style:top="{at.top}px" style:min-inline-size="{at.width}px">
      <Menu
        inline
        items={menuItems}
        {active}
        label={t('editor-suggestions')}
        onpick={(item) => {
          const input = list?.closest('table')?.querySelector<HTMLInputElement>(`[data-row="${at.index}"] input[data-field="${at.field}"]`) ?? null;
          choose(at.index, at.field, item.label, input);
        }}
      />
    </div>
  {/if}
</div>

{#snippet row(r: KeyValue_Serialize | null, index: number)}
  {@const off = r !== null && r.enabled === false}
  <tr
    class:off
    class:dragging={dragFrom === index}
    class:drop-before={dropAt?.index === index && !dropAt.after && dragFrom !== null}
    class:drop-after={dropAt?.index === index && dropAt.after && dragFrom !== null}
    data-row={index}
    data-testid={r ? 'kv-row' : undefined}
    data-key={r ? r.key : undefined}
    ondragover={r ? (e) => onDragOver(e, index) : undefined}
    ondrop={r ? (e) => onDrop(e, index) : undefined}
    oncontextmenu={r ? (e) => rowMenu(e, index) : undefined}
  >
    <td class="cc">
      {#if r}
        <button
          type="button"
          class="ib handle"
          draggable="true"
          data-testid="kv-drag-handle"
          aria-label={t('editor-kv-drag', { name: name(r) })}
          title={t('editor-kv-drag', { name: name(r) })}
          ondragstart={(e) => onDragStart(e, index)}
          ondragend={onDragEnd}
          onkeydown={(e) => onHandleKey(e, index)}
        >
          <Icon name="grip-vertical" size={13} />
        </button>
        <input
          type="checkbox"
          data-testid="kv-toggle"
          checked={r.enabled ?? true}
          aria-label={t('editor-kv-enabled', { name: name(r) })}
          onchange={() => toggle(index)}
        />
      {:else}
        <span class="add-mark" aria-hidden="true"><Icon name="plus" size={12} /></span>
      {/if}
    </td>
    {#each FIELDS as field (field)}
      {@const expanded = open?.index === index && open.field === field && menuItems.length > 0}
      <td class="mono">
        {#if r && field === 'value' && secretColumn && r.secret}
          {@render secretCell(r.key, name(r))}
        {:else}
          <span class="cell-box">
            <input
              class="cell"
              class:drawn={!!(r && field === 'value' && context)}
              data-field={field}
              value={r ? r[field] : ''}
              title={(typed[cellKey(index, field)] ?? r?.[field]) || undefined}
              placeholder={r ? '' : field === 'key' ? (addLabel ?? t('editor-kv-new-key')) : t('editor-kv-new-value')}
              aria-label={t(field === 'key' ? 'editor-kv-key' : 'editor-kv-value')}
              spellcheck="false"
              autocomplete="off"
              role={suggest ? 'combobox' : undefined}
              aria-autocomplete={suggest ? 'list' : undefined}
              aria-expanded={suggest ? expanded : undefined}
              aria-activedescendant={expanded ? menuItems[active]?.id : undefined}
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
            {#if r && field === 'key'}
              <!-- The row's text names its key, as the overlay does for its value (find in page, copying the row). -->
              <span class="sr" aria-hidden="true">{typed[cellKey(index, field)] ?? r.key}</span>
            {/if}
            {#if r && field === 'value' && context}
              <TemplateOverlay
                value={typed[cellKey(index, field)] ?? r.value}
                {context}
                field={templateField ? { type: templateField, index, part: 'value' } : null}
                draw
              />
            {/if}
          </span>
        {/if}
      </td>
    {/each}
    {#if promptColumn}
      <td class="cc">
        {#if r}
          <input
            type="checkbox"
            data-testid="kv-prompt"
            checked={Boolean(r.prompt)}
            aria-label={t('template-kv-prompt-label', { name: name(r) })}
            title={t('template-kv-prompt-label', { name: name(r) })}
            onchange={() => togglePrompt(index)}
          />
        {/if}
      </td>
    {/if}
    {#if secretColumn}
      <td class="cc">
        {#if r}
          <input
            type="checkbox"
            data-testid="kv-secret"
            checked={Boolean(r.secret)}
            aria-label={t('secrets-kv-label', { name: name(r) })}
            title={t('secrets-kv-label', { name: name(r) })}
            onchange={() => toggleSecret(index)}
          />
        {/if}
      </td>
    {/if}
    {#if describe}
      <td>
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
        {/if}
        {#if from === undefined}{@render removeButton(r, index)}{/if}
      </td>
    {/if}
    {#if from !== undefined}<td class="dim">{r ? from : ''}{@render removeButton(r, index)}</td>{/if}
  </tr>
{/snippet}

{#snippet removeButton(r: KeyValue_Serialize | null, index: number)}
  {#if r}
    <button
      type="button"
      class="ib remove"
      aria-label={t('editor-kv-remove', { name: name(r) })}
      title={t('editor-kv-remove', { name: name(r) })}
      onclick={() => remove(index)}
    >
      <Icon name="x" size={12} />
    </button>
  {/if}
{/snippet}

<style>
  /* The Bulk Edit link sits over the add row's last cell, whose text it never covers. */
  .kv {
    position: relative;
    display: flex;
    flex-direction: column;
  }
  /* Columns: the checkbox, then key, value and description share what is left; From is narrow. */
  th.from {
    inline-size: calc(var(--s1) * 27.5);
  }
  /* The header names the columns in secondary text, a firmer line under it than between rows. */
  th {
    font-weight: var(--fw-semibold);
    border-block-end-color: var(--sep-strong);
  }
  /* The add row: a plus in the checkbox column and its hint in placeholder text, secondary to the rows above. */
  .add-mark {
    display: inline-flex;
    color: var(--fg-2);
  }
  tr:not([data-testid]) input::placeholder {
    color: var(--fg-ph);
  }
  /* The drag handle and the remove button show on hover at the row's ends, over the cells. */
  td.cc,
  td:last-child {
    position: relative;
  }
  .handle {
    position: absolute;
    inset-block-start: 50%;
    inset-inline-start: 0;
    translate: 0 -50%;
    inline-size: var(--s2);
  }
  .remove {
    position: absolute;
    inset-block-start: 50%;
    inset-inline-end: var(--s1);
    translate: 0 -50%;
  }
  /* The add row reads as a hint in the key cell; the value cell names itself once the row is being filled. */
  tr:not([data-testid]) input[data-field='key']:not(:focus)::placeholder,
  tr:not([data-testid]) input[data-field='value']::placeholder {
    font-family: var(--font);
    font-size: var(--fs-mono);
  }
  tr:not([data-testid]):not(:focus-within) input[data-field='value']::placeholder {
    color: transparent;
  }
  /* Typing a new key shows a small field, its focus ring around it. */
  tr:not([data-testid]) input.cell[data-field='key']:focus {
    flex: none;
    inline-size: calc(var(--s8) * 4.375);
    block-size: calc(var(--s1) * 4.5);
    padding-inline: var(--s2);
    border-radius: var(--r-sm);
    background: var(--bg);
    box-shadow:
      inset 0 0 0 var(--hairline) var(--accent),
      0 0 0 var(--ring-field) var(--focus);
    outline: none;
  }
  /* A key/value cell and, for values, its template overlay share one box. */
  .cell-box {
    position: relative;
    display: flex;
    align-items: center;
    min-inline-size: 0;
    block-size: 100%;
  }
  /* The cell has no border and no inline padding, so its template overlay has none either: tokens lie on the text. */
  .cell-box :global(.overlay) {
    inset: 0;
    padding-inline: 0;
  }
  /* A secret value is never a text field: a mask (or the revealed value) with set/reveal buttons. */
  .secret-box {
    gap: var(--s05);
  }
  .masked {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    color: var(--fg-2);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .masked.shown {
    color: var(--fg);
    user-select: text;
  }
  /* Cells read as plain table text; the field shows only on hover and focus. */
  input.cell {
    flex: 1;
    inline-size: 100%;
    min-inline-size: 0;
    padding: 0;
    border: 0;
    border-radius: var(--r-xs);
    background: transparent;
    color: inherit;
    font: inherit;
    text-overflow: ellipsis;
  }
  /* A value with its template overlay: the overlay draws the text, the field keeps the caret. */
  input.cell.drawn {
    color: transparent;
    caret-color: var(--fg);
  }
  input.cell:hover {
    background: var(--fill-1);
  }
  input.cell:focus-visible {
    background: var(--bg);
    outline-offset: 0;
  }
  input[type='checkbox'] {
    margin: 0;
    accent-color: var(--accent);
  }
  tr.off input.cell {
    color: var(--fg-2);
    text-decoration: line-through;
    text-decoration-color: color-mix(in oklch, var(--fg-2), transparent 50%);
  }
  tr.off .cell-box :global(.overlay.draw) {
    color: var(--fg-2);
    text-decoration: line-through;
    text-decoration-color: color-mix(in oklch, var(--fg-2), transparent 50%);
  }
  tr.off input[data-field='description'] {
    text-decoration: none;
  }
  .ib {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    inline-size: var(--s5);
    block-size: var(--s5);
    padding: 0;
    border: 0;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--fg-2);
  }
  .ib:hover {
    background: var(--fill-1);
    color: var(--fg);
  }
  /* The handle is the one place a row can be grabbed, so it keeps the grab cursor. */
  .handle {
    cursor: grab;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  tr:hover .handle,
  .handle:focus-visible {
    opacity: 1;
  }
  .remove {
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  tr:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }
  tr.dragging {
    opacity: 0.45;
  }
  tr.drop-before td {
    box-shadow: inset 0 var(--s05) 0 var(--accent);
  }
  /* The line at the bottom edge, painted without moving the row. */
  tr.drop-after td {
    background-image: linear-gradient(to top, var(--accent) var(--s05), transparent var(--s05));
  }
  textarea {
    block-size: auto;
    padding: var(--s2);
    font-family: var(--mono);
    font-size: var(--fs-mono);
    resize: vertical;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    padding: var(--s1) var(--s2);
  }
  .kv:not(.bulk) .foot {
    position: absolute;
    inset-block-end: 0;
    inset-inline-end: 0;
    align-items: center;
    block-size: calc(var(--s1) * 6.5);
    padding-block: 0;
  }
  /* The suggestion menu opens under the cell being typed in. */
  .suggest {
    position: fixed;
    z-index: var(--z-menu);
    margin-block-start: calc(var(--s05) * -1);
    margin-inline-start: var(--s05);
  }
  @media (hover: none) {
    .handle,
    .remove {
      opacity: 1;
    }
  }
</style>
