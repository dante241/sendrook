<script lang="ts">
  import { onMount } from 'svelte';
  import type { SecretScope, TemplateIssue } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { env } from '../../stores/env';
  import { tabs } from '../../stores/tabs';
  import { toasts } from '../../stores/toasts';
  import { vars } from '../../stores/vars';
  import { suggestSecretName } from './leak-name';

  // Quick fix of a plain-text secret (`secret.plaintext` issue): the user confirms the variable name
  // (suggested per D24) and the scope (the active environment, else Globals); `secret_extract` moves
  // the text into the secret store, adds the secret row and leaves `{{name}}` in the draft. The open
  // request then shows the new draft and the variable contexts are read again.
  let { requestId, issue, onapplied }: { requestId: string; issue: TemplateIssue; onapplied: () => void } = $props();

  const snapshot = env.snapshot;

  let name = $state('');
  let scope = $state<'environment' | 'globals' | null>(null);
  let busy = $state(false);

  const active = $derived($snapshot?.environments.find((e) => e.id === $snapshot?.active) ?? null);
  // Default once the snapshot is known; the user's choice is kept afterwards.
  const chosen = $derived(scope ?? ($snapshot ? (active ? 'environment' : 'globals') : null));

  const uid = $props.id();

  /** The header or param name the leak sits in, from the draft (the issue only has its index). */
  async function fieldKey(): Promise<string | null> {
    const field = issue.field;
    if (field.type !== 'header' && field.type !== 'param') return null;
    try {
      const { request } = await ipc.call('request_get', { id: requestId });
      const rows = field.type === 'header' ? request.headers : request.params;
      return rows?.[field.index]?.key ?? null;
    } catch {
      return null;
    }
  }

  onMount(() => {
    if (!$snapshot) void env.load();
    void fieldKey().then((key) => {
      if (!name) name = suggestSecretName(issue, key);
    });
  });

  async function apply(e?: SubmitEvent) {
    e?.preventDefault();
    const snap = $snapshot;
    if (busy || !snap || !chosen || !name.trim()) return;
    const target: SecretScope = chosen === 'environment' && active ? { type: 'environment', id: active.id } : { type: 'globals' };
    busy = true;
    try {
      const draft = await ipc.call('secret_extract', {
        requestId,
        field: issue.field,
        start: issue.start,
        end: issue.end,
        name: name.trim(),
        scope: target,
        expectedRevision: snap.revision,
      });
      // Show the new draft in the request's tabs: reload them, then mark them as the draft says.
      tabs.markDirty(requestId, false);
      tabs.reload([requestId]);
      tabs.markDirty(requestId, draft.dirty);
      void env.load();
      void vars.reload(requestId);
      onapplied();
    } catch (err) {
      toasts.error(errorInfo(err));
    } finally {
      busy = false;
    }
  }
</script>

<form class="leak-fix" data-testid="leak-fix" aria-labelledby="leak-fix-title-{uid}" onsubmit={apply}>
  <p class="title" id="leak-fix-title-{uid}">{t('template-leak-fix-title')}</p>
  <label>
    <span>{t('template-leak-fix-name')}</span>
    <input data-testid="leak-fix-name" bind:value={name} autocomplete="off" spellcheck="false" />
  </label>
  <label>
    <span>{t('template-leak-fix-scope')}</span>
    <select
      data-testid="leak-fix-scope"
      value={chosen ?? ''}
      disabled={!$snapshot}
      onchange={(e) => (scope = e.currentTarget.value as 'environment' | 'globals')}
    >
      {#if active}
        <option value="environment">{active.name}</option>
      {/if}
      <option value="globals">{t('env-globals')}</option>
    </select>
  </label>
  <button type="submit" class="primary" data-testid="leak-fix-apply" disabled={busy || !name.trim() || !chosen}>
    {t('template-leak-fix-apply')}
  </button>
</form>

<style>
  .leak-fix {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-inline-size: calc(var(--space-8) * 7);
    padding: var(--space-4);
    background: var(--color-bg);
    border: var(--border-width) solid var(--color-border);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-popover);
    color: var(--color-text);
    font-size: var(--font-size-chrome);
    white-space: normal;
  }
  .title {
    margin: 0;
    font-weight: var(--font-weight-semibold);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  button {
    align-self: flex-end;
  }
</style>
