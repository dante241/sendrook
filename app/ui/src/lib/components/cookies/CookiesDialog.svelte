<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { CookieRow } from '../../bindings';
  import { t } from '../../i18n';
  import { formatDate } from '../../i18n/format';
  import { cookies } from '../../stores/cookies';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Check from '../../ui/Check.svelte';
  import Empty from '../../ui/Empty.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Icon from '../../ui/Icon.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Table from '../../ui/Table.svelte';
  import TextField from '../../ui/TextField.svelte';

  // The cookie jar of the workspace: one table (sorted by domain, path, name) filtered by the search
  // field, a selected cookie edited in the card below, + / − under the table to add or remove one,
  // and Clear All asked first in an alert (it cannot be undone). Every write goes through the
  // `cookies` store, which sends the revision shown.
  let { onclose }: { onclose: () => void } = $props();

  const uid = $props.id();
  const snapshot = cookies.snapshot;

  const keyOf = (c: CookieRow) => `${c.domain}\u0000${c.path}\u0000${c.name}`;
  const order = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

  const rows = $derived(
    [...($snapshot?.cookies ?? [])].sort(
      (a, b) => order(a.domain, b.domain) || order(a.path, b.path) || order(a.name, b.name),
    ),
  );

  let query = $state('');
  /** Rows whose domain or name contains the search text, case aside. */
  const visible = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return rows;
    return rows.filter((c) => c.domain.toLowerCase().includes(q) || c.name.toLowerCase().includes(q));
  });
  const domainCount = $derived(new Set(rows.map((c) => c.domain)).size);

  /** The chosen row; the first visible one while nothing (still shown) is chosen. */
  let chosen = $state<string | null>(null);
  const selected = $derived(visible.find((c) => keyOf(c) === chosen) ?? visible[0] ?? null);

  let clearing = $state(false);
  let adding = $state(false);
  let draft = $state({ domain: '', path: '/', name: '', value: '' });
  const canSave = $derived(draft.domain.trim() !== '' && draft.name.trim() !== '' && draft.path.trim() !== '');

  onMount(() => void cookies.load());

  function expires(row: CookieRow): string {
    if (!row.expires) return t('cookies-session');
    const ms = Date.parse(row.expires);
    return Number.isNaN(ms) ? row.expires : formatDate(ms / 1000);
  }

  function flags(row: CookieRow): string[] {
    const out: string[] = [];
    if (row.secure) out.push(t('cookies-flag-secure'));
    if (row.http_only) out.push(t('cookies-flag-http-only'));
    if (row.same_site) out.push(t('cookies-flag-same-site', { value: row.same_site }));
    return out;
  }

  /** Arrow keys move the selection through the visible rows. */
  function keydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const at = selected ? visible.indexOf(selected) : -1;
    const next = visible[Math.min(visible.length - 1, Math.max(0, at + (e.key === 'ArrowDown' ? 1 : -1)))];
    if (next) chosen = keyOf(next);
  }

  /** Commits an edited value (on change: Enter or leaving the field); an unchanged value sends nothing. */
  function editValue(row: CookieRow, e: Event) {
    const value = (e.currentTarget as HTMLInputElement).value;
    if (value !== row.value) void cookies.set({ ...row, value });
  }

  function editFlag(row: CookieRow, flag: 'secure' | 'http_only', e: Event) {
    void cookies.set({ ...row, [flag]: (e.currentTarget as HTMLInputElement).checked });
  }

  function remove() {
    if (selected) void cookies.remove(selected.domain, selected.path, selected.name);
  }

  async function startAdd() {
    draft = { domain: '', path: '/', name: '', value: '' };
    adding = true;
    await tick();
    document.getElementById(`${uid}-new-domain`)?.focus();
  }

  async function saveNew(e: SubmitEvent) {
    e.preventDefault();
    if (!canSave) return;
    const row: CookieRow = {
      domain: draft.domain.trim(),
      path: draft.path.trim(),
      name: draft.name.trim(),
      value: draft.value,
      expires: null,
      secure: false,
      http_only: false,
      same_site: null,
      host_only: true,
      persistent: false,
    };
    adding = false;
    chosen = keyOf(row);
    await cookies.set(row);
  }

  async function confirmClear() {
    clearing = false;
    await cookies.clear(null);
  }
</script>

<Sheet title={t('cookies-title')} width="lg" testid="cookies-dialog" {onclose}>
  <div class="top">
    <span class="cap">{t('cookies-note')}</span>
    <span class="find"><SearchField bind:value={query} placeholderKey="cookies-search" testid="cookies-search" /></span>
  </div>

  <div class="list">
    {#if visible.length === 0}
      <Empty data-testid="cookies-empty">{rows.length ? t('cookies-no-match') : t('cookies-empty')}</Empty>
    {:else}
      <Table testid="cookies-table" aria-label={t('cookies-title')} tabindex={0} onkeydown={keydown}>
        <thead>
          <tr>
            <th class="domain">{t('cookies-col-domain')}</th>
            <th>{t('cookies-col-name')}</th>
            <th>{t('cookies-col-value')}</th>
            <th class="path">{t('cookies-col-path')}</th>
            <th class="expires">{t('cookies-col-expires')}</th>
            <th class="flag-col">{t('cookies-col-flags')}</th>
          </tr>
        </thead>
        <tbody>
          {#each visible as row (keyOf(row))}
            {@const on = selected === row}
            <tr data-testid="cookie-row" class:on aria-selected={on} onclick={() => (chosen = keyOf(row))}>
              <td class="mono" title={row.domain}>{row.domain}</td>
              <td class="mono" title={row.name}>{row.name}</td>
              <td class="mono" title={row.value} data-selectable>{row.value}</td>
              <td class="mono">{row.path}</td>
              <td title={expires(row)}><span class="dim">{expires(row)}</span></td>
              <td><span class="dim flags">{#each flags(row) as f (f)}<span>{f}</span>{/each}</span></td>
            </tr>
          {/each}
        </tbody>
      </Table>
    {/if}
    <div class="bar bot">
      <button type="button" class="tb" data-testid="cookie-add" aria-label={t('cookies-add')} title={t('cookies-add')} onclick={startAdd}>
        <Icon name="plus" size={12} />
      </button>
      <button
        type="button"
        class="tb"
        data-testid="cookie-remove"
        aria-label={t('cookies-remove')}
        title={t('cookies-remove')}
        disabled={!selected}
        onclick={remove}
      >
        <Icon name="minus" size={12} />
      </button>
      <span class="sp"></span>
      <span data-testid="cookies-count">{t('cookies-count', { cookies: rows.length, domains: domainCount })}</span>
    </div>
  </div>

  {#if adding}
    <form onsubmit={saveNew}>
      <Card testid="cookie-new">
        <FormRow label={t('cookies-col-domain')} id="{uid}-l-domain">
          <span class="field"><TextField id="{uid}-new-domain" bind:value={draft.domain} mono autocomplete="off" spellcheck="false" aria-labelledby="{uid}-l-domain" /></span>
        </FormRow>
        <FormRow label={t('cookies-col-path')} id="{uid}-l-path">
          <span class="field"><TextField bind:value={draft.path} mono autocomplete="off" spellcheck="false" aria-labelledby="{uid}-l-path" /></span>
        </FormRow>
        <FormRow label={t('cookies-col-name')} id="{uid}-l-name">
          <span class="field"><TextField bind:value={draft.name} mono autocomplete="off" spellcheck="false" aria-labelledby="{uid}-l-name" /></span>
        </FormRow>
        <FormRow label={t('cookies-col-value')} id="{uid}-l-value">
          <span class="field"><TextField bind:value={draft.value} mono autocomplete="off" spellcheck="false" aria-labelledby="{uid}-l-value" /></span>
        </FormRow>
        <div class="frow acts">
          <span class="sp"></span>
          <Button onclick={() => (adding = false)}>{t('app-confirm-cancel')}</Button>
          <Button type="submit" testid="cookie-save" disabled={!canSave}>{t('cookies-save')}</Button>
        </div>
      </Card>
    </form>
  {:else if selected}
    {#key keyOf(selected)}
      <div class="edit">
        <Card testid="cookie-editor">
          <FormRow label={t('cookies-col-value')} id="{uid}-l-edit">
            <span class="field">
              <TextField
                value={selected.value}
                mono
                testid="cookie-value"
                aria-labelledby="{uid}-l-edit"
                autocomplete="off"
                spellcheck="false"
                onchange={(e) => editValue(selected, e)}
              />
            </span>
          </FormRow>
          <FormRow label={t('cookies-col-expires')}>
            <span class="mono" data-testid="cookie-expires">{expires(selected)}</span>
            <Check checked={selected.secure} testid="cookie-secure" onchange={(e) => editFlag(selected, 'secure', e)}>
              {t('cookies-flag-secure')}
            </Check>
            <Check checked={selected.http_only} testid="cookie-http-only" onchange={(e) => editFlag(selected, 'http_only', e)}>
              {t('cookies-flag-http-only')}
            </Check>
          </FormRow>
        </Card>
      </div>
    {/key}
  {/if}

  {#snippet footer()}
    <Button variant="danger" testid="cookies-clear-all" disabled={rows.length === 0} onclick={() => (clearing = true)}>
      {t('cookies-clear-all')}
    </Button>
    <Button variant="default" testid="cookies-done" onclick={onclose}>{t('cookies-done')}</Button>
  {/snippet}
</Sheet>

{#if clearing}
  <Alert
    titleKey="cookies-clear-all-title"
    message={t('cookies-clear-body')}
    testid="cookies-clear-alert"
    onclose={() => (clearing = false)}
    actions={[
      { labelKey: 'app-confirm-cancel', variant: 'normal', testid: 'cookies-clear-cancel', run: () => (clearing = false) },
      { labelKey: 'cookies-clear-confirm', variant: 'danger', testid: 'cookies-clear-confirm', run: confirmClear },
    ]}
  />
{/if}

<style>
  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2);
    margin-block-end: var(--s2);
  }
  .top .cap {
    flex: 1;
    min-inline-size: calc(var(--s1) * 50);
  }
  .find {
    display: flex;
    inline-size: calc(var(--s1) * 50);
  }
  .find > :global(*) {
    flex: 1;
  }
  .list {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border-radius: var(--r-sm);
    background: var(--bg);
    box-shadow: 0 0 0 var(--hairline) var(--sep);
  }
  .list .bar.bot {
    gap: var(--s05);
    padding: 0 var(--s1);
    background: var(--bg-2);
  }
  .domain {
    inline-size: 22%;
  }
  .path {
    inline-size: calc(var(--s1) * 12);
  }
  .expires {
    inline-size: calc(var(--s1) * 42);
  }
  .flag-col {
    inline-size: calc(var(--s1) * 36);
  }
  tbody tr {
    cursor: default;
  }
  .flags {
    display: inline-flex;
    gap: var(--s1);
  }
  /* The add form and the editor of the selected cookie sit below the list. */
  form,
  .edit {
    margin-block-start: var(--s3);
  }
  .field {
    display: flex;
    flex: 1 1 calc(var(--s1) * 75);
  }
  .field > :global(input) {
    flex: 1;
  }
</style>
