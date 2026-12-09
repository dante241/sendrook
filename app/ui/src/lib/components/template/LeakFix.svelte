<script lang="ts">
  import { onMount } from 'svelte';
  import type { SecretScope, TemplateIssue } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { env } from '../../stores/env';
  import { tabs } from '../../stores/tabs';
  import { notify } from '../../stores/notify';
  import { vars } from '../../stores/vars';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Menu from '../../ui/Menu.svelte';
  import TextField from '../../ui/TextField.svelte';
  import { suggestSecretName } from './leak-name';

  // Quick fix of a plain-text secret (`secret.plaintext` issue), a warning card: the user confirms
  // the variable name and picks the scope from a menu (the active environment, else Globals); `secret_extract` moves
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

  type Scope = 'environment' | 'globals';
  /** The scopes offered, the active environment first; the item id names the scope. */
  const scopes = $derived([
    ...(active ? [{ id: `${uid}-environment`, label: active.name, scope: 'environment' as Scope }] : []),
    { id: `${uid}-globals`, label: t('env-globals'), scope: 'globals' as Scope },
  ]);
  const chosenLabel = $derived(scopes.find((s) => s.scope === chosen)?.label ?? '');
  let menuOpen = $state(false);
  let highlighted = $state(0);

  function openMenu() {
    highlighted = Math.max(0, scopes.findIndex((s) => s.scope === chosen));
    menuOpen = true;
  }

  function pick(next: Scope) {
    scope = next;
    menuOpen = false;
  }

  function onScopeKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && menuOpen) {
      e.preventDefault();
      menuOpen = false;
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!menuOpen) return openMenu();
      highlighted = (highlighted + (e.key === 'ArrowDown' ? 1 : scopes.length - 1)) % scopes.length;
    } else if ((e.key === 'Enter' || e.key === ' ') && menuOpen) {
      e.preventDefault();
      pick(scopes[highlighted].scope);
    }
  }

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
      notify.error(errorInfo(err));
    } finally {
      busy = false;
    }
  }
</script>

<form class="leak-fix box warn" data-testid="leak-fix" aria-labelledby="leak-fix-title-{uid}" onsubmit={apply}>
  <p class="title" id="leak-fix-title-{uid}"><Icon name="triangle-alert" size={15} />{t('template-leak-fix-title')}</p>
  <label>
    <span>{t('template-leak-fix-name')}</span>
    <TextField testid="leak-fix-name" bind:value={name} mono autocomplete="off" spellcheck="false" />
  </label>
  <div class="scope">
    <span id="leak-fix-scope-{uid}">{t('template-leak-fix-scope')}</span>
    <button
      type="button"
      class="btn pick"
      data-testid="leak-fix-scope"
      aria-haspopup="listbox"
      aria-expanded={menuOpen}
      aria-labelledby="leak-fix-scope-{uid} leak-fix-scope-value-{uid}"
      aria-activedescendant={menuOpen ? scopes[highlighted]?.id : undefined}
      disabled={!$snapshot}
      onclick={() => (menuOpen ? (menuOpen = false) : openMenu())}
      onkeydown={onScopeKey}
      onblur={() => (menuOpen = false)}
    >
      <span id="leak-fix-scope-value-{uid}">{chosenLabel}</span>
      <Icon name="chevron-down" size={12} />
    </button>
    {#if menuOpen}
      <Menu items={scopes} active={highlighted} label={t('template-leak-fix-scope')} onpick={(item) => pick(item.scope)} />
    {/if}
  </div>
  <div class="foot">
    <Button type="submit" variant="default" testid="leak-fix-apply" disabled={busy || !name.trim() || !chosen}>
      {t('template-leak-fix-apply')}
    </Button>
  </div>
</form>

<style>
  /* A warning card (the leak) floating under the field it was opened from. */
  .leak-fix {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    min-inline-size: calc(var(--s8) * 7);
    padding: var(--s3);
    background: var(--warn-soft);
    box-shadow:
      inset 0 0 0 var(--hairline) color-mix(in srgb, var(--warn) 35%, transparent),
      var(--sh-pop);
    color: var(--fg);
    font-family: var(--font);
    font-size: var(--fs-chrome);
    white-space: normal;
  }
  .title {
    display: flex;
    align-items: center;
    gap: var(--s2);
    margin: 0;
    font-weight: var(--fw-semibold);
  }
  .title :global(svg) {
    flex: none;
    color: var(--warn);
  }
  label,
  .scope {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
  }
  .scope {
    position: relative;
  }
  .pick {
    justify-content: space-between;
    gap: var(--s2);
  }
  .foot {
    display: flex;
    justify-content: flex-end;
  }
</style>
