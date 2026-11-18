<script lang="ts">
  import { onMount } from 'svelte';
  import type { CookieRow } from '../../bindings';
  import { t } from '../../i18n';
  import { formatDate } from '../../i18n/format';
  import { cookies } from '../../stores/cookies';
  import Modal from '../common/Modal.svelte';
  import EmptyState from '../common/EmptyState.svelte';

  // The cookie jar of the workspace: one table per domain (sorted), each cookie with its value editable
  // in place, delete per cookie, clear per domain or all (asked first), and adding a cookie. Every write
  // goes through the `cookies` store, which sends the revision shown.
  let { onclose }: { onclose: () => void } = $props();

  const snapshot = cookies.snapshot;
  const groups = $derived.by(() => {
    const byDomain = new Map<string, CookieRow[]>();
    for (const c of $snapshot?.cookies ?? []) byDomain.set(c.domain, [...(byDomain.get(c.domain) ?? []), c]);
    const order = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
    return [...byDomain.entries()]
      .sort(([a], [b]) => order(a, b))
      .map(([domain, rows]) => ({
        domain,
        rows: rows.sort((a, b) => order(a.path, b.path) || order(a.name, b.name)),
      }));
  });

  /** What a confirmation clears: one domain, or every cookie (`null`). */
  let clearing = $state<{ domain: string | null } | null>(null);
  let adding = $state(false);
  let draft = $state({ domain: '', path: '/', name: '', value: '' });
  const canSave = $derived(draft.domain.trim() !== '' && draft.name.trim() !== '' && draft.path.trim() !== '');

  onMount(() => void cookies.load());

  function expires(row: CookieRow): string {
    if (!row.expires) return t('cookies-session');
    const ms = Date.parse(row.expires);
    return Number.isNaN(ms) ? row.expires : formatDate(ms / 1000);
  }

  /** Commits an edited value (on change: Enter or leaving the field); an unchanged value sends nothing. */
  function editValue(row: CookieRow, e: Event) {
    const value = (e.currentTarget as HTMLInputElement).value;
    if (value !== row.value) void cookies.set({ ...row, value });
  }

  function startAdd() {
    draft = { domain: '', path: '/', name: '', value: '' };
    adding = true;
  }

  async function saveNew() {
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
    await cookies.set(row);
  }

  async function confirmClear() {
    const target = clearing;
    clearing = null;
    if (target) await cookies.clear(target.domain);
  }
</script>

<Modal title={t('cookies-title')} testid="cookies-dialog" {onclose}>
  <div class="toolbar">
    <button type="button" class="subtle" data-testid="cookie-add" onclick={startAdd}>{t('cookies-add')}</button>
    <button
      type="button"
      class="subtle"
      data-testid="cookie-clear-all"
      disabled={groups.length === 0}
      onclick={() => (clearing = { domain: null })}
    >
      {t('cookies-clear-all')}
    </button>
  </div>

  {#if adding}
    <form
      class="add"
      onsubmit={(e) => {
        e.preventDefault();
        void saveNew();
      }}
    >
      <label>{t('cookies-col-domain')}<input bind:value={draft.domain} autocomplete="off" spellcheck="false" /></label>
      <label>{t('cookies-col-path')}<input bind:value={draft.path} autocomplete="off" spellcheck="false" /></label>
      <label>{t('cookies-col-name')}<input bind:value={draft.name} autocomplete="off" spellcheck="false" /></label>
      <label>{t('cookies-col-value')}<input bind:value={draft.value} autocomplete="off" spellcheck="false" /></label>
      <div class="actions">
        <button type="button" onclick={() => (adding = false)}>{t('app-confirm-cancel')}</button>
        <button type="submit" class="primary" data-testid="cookie-save" disabled={!canSave}>{t('cookies-save')}</button>
      </div>
    </form>
  {/if}

  {#if groups.length === 0}
    <EmptyState message={t('cookies-empty')} />
  {:else}
    {#each groups as g (g.domain)}
      <section>
        <div class="domain" data-testid="cookie-domain">
          <h3 title={g.domain}>{g.domain}</h3>
          <button
            type="button"
            class="subtle"
            data-testid="cookie-clear-domain"
            aria-label={t('cookies-clear-domain-label', { domain: g.domain })}
            onclick={() => (clearing = { domain: g.domain })}
          >
            {t('cookies-clear-domain')}
          </button>
        </div>
        <table class="data-table">
          <thead>
            <tr>
              <th>{t('cookies-col-name')}</th>
              <th>{t('cookies-col-value')}</th>
              <th>{t('cookies-col-path')}</th>
              <th>{t('cookies-col-expires')}</th>
              <th>{t('cookies-col-flags')}</th>
              <th><span class="visually-hidden">{t('cookies-col-actions')}</span></th>
            </tr>
          </thead>
          <tbody>
            {#each g.rows as row (`${row.path}\u0000${row.name}`)}
              <tr data-testid="cookie-row">
                <td class="name" title={row.name}>{row.name}</td>
                <td>
                  <input
                    data-testid="cookie-value"
                    aria-label={t('cookies-value-label', { name: row.name })}
                    value={row.value}
                    onchange={(e) => editValue(row, e)}
                    autocomplete="off"
                    spellcheck="false"
                  />
                </td>
                <td>{row.path}</td>
                <td>{expires(row)}</td>
                <td class="flags">
                  {#if row.secure}<span class="flag">{t('cookies-flag-secure')}</span>{/if}
                  {#if row.http_only}<span class="flag">{t('cookies-flag-http-only')}</span>{/if}
                  {#if row.same_site}<span class="flag">{t('cookies-flag-same-site', { value: row.same_site })}</span>{/if}
                </td>
                <td>
                  <button
                    type="button"
                    class="subtle"
                    data-testid="cookie-delete"
                    aria-label={t('cookies-delete-label', { name: row.name })}
                    onclick={() => void cookies.remove(row.domain, row.path, row.name)}
                  >
                    {t('cookies-delete')}
                  </button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </section>
    {/each}
  {/if}
</Modal>

{#if clearing}
  <Modal
    title={clearing.domain === null
      ? t('cookies-clear-all-title')
      : t('cookies-clear-domain-title', { domain: clearing.domain })}
    testid="confirm-dialog"
    onclose={() => (clearing = null)}
  >
    <p>{t('cookies-clear-body')}</p>
    {#snippet footer()}
      <button type="button" data-testid="confirm-cancel" onclick={() => (clearing = null)}>{t('app-confirm-cancel')}</button>
      <button type="button" class="primary" data-testid="confirm-clear" onclick={confirmClear}>
        {t('cookies-clear-confirm')}
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .toolbar {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-block-end: var(--space-4);
  }
  .add {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--space-3);
    margin-block-end: var(--space-5);
    padding: var(--space-4);
    border: var(--border-width) solid var(--color-border);
    border-radius: var(--radius-md);
  }
  .add label {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-inline-size: 0;
    font-size: var(--font-size-small);
    color: var(--color-text-muted);
  }
  .add .actions {
    grid-column: 1 / -1;
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
  section + section {
    margin-block-start: var(--space-5);
  }
  .domain {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding-block-end: var(--space-2);
    border-block-end: var(--border-width) solid var(--color-border);
  }
  h3 {
    flex: 1;
    margin: 0;
    overflow: hidden;
    font-family: var(--font-mono);
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  td {
    vertical-align: middle;
  }
  .name {
    max-inline-size: calc(var(--space-8) * 4);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  td input {
    inline-size: 100%;
    font: inherit;
  }
  .flags {
    white-space: nowrap;
  }
  .flag {
    display: inline-block;
    margin-inline-end: var(--space-1);
    padding: 0 var(--space-2);
    border-radius: var(--radius-sm);
    background: var(--color-surface-2);
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
  }
  p {
    margin: 0;
    color: var(--color-text-muted);
  }
</style>
