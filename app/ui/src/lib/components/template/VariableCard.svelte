<script lang="ts">
  import { onMount } from 'svelte';
  import type { TemplateField, VariableContext, VarLayer } from '../../bindings';
  import { classifyToken, tokenIssue, tokenTitle } from '../../cm/variables';
  import { addVariable, scopeOfLayer, setVariableValue, suggestVariableName, type VarScope } from '../../env-add';
  import { t } from '../../i18n';
  import { env } from '../../stores/env';
  import { vars } from '../../stores/vars';
  import type { TemplateToken } from '../../template-tokens';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Menu from '../../ui/Menu.svelte';
  import TextField from '../../ui/TextField.svelte';

  // The card of one `{{token}}` (hover or click it in a templated field or the body editor): where
  // its value comes from and the value itself (never a secret's), editable inline for the active
  // environment and Globals; an undefined variable gets a value field and a scope to add it to.
  // With `selection` it turns selected plain text into a variable instead and asks the host to put
  // `{{name}}` in its place (`onreplace`). Writes go through `env-add`, then the request's variable
  // context is read again so the token's colour follows.
  let {
    requestId,
    context,
    token,
    field = null,
    selection,
    onreplace,
    ondone,
    at,
  }: {
    requestId: string;
    context: VariableContext | null;
    token?: TemplateToken;
    field?: TemplateField | null;
    /** Selected plain text to turn into a variable (selection mode). */
    selection?: string;
    onreplace?: (name: string) => void;
    /** Called once a Save or Add went through (the host may close the card). */
    ondone?: () => void;
    /** Viewport point the card floats at (under a token of a native field); none inside an editor tooltip. */
    at?: { left: number; top: number };
  } = $props();

  const snapshot = env.snapshot;
  const uid = $props.id();

  const active = $derived($snapshot?.environments.find((e) => e.id === $snapshot?.active) ?? null);
  const info = $derived(token?.kind === 'variable' ? context?.variables.find((v) => v.name === token.name) : undefined);
  const tokenState = $derived(token ? classifyToken(token, context, field) : null);
  const issue = $derived(token ? tokenIssue(token, context, field) : undefined);
  /** A plain variable nobody defines: the card offers to add it. */
  const addable = $derived(token?.kind === 'variable' && !info && (!issue || issue.diagnostic.code === 'template.undefined'));
  /** The engine's reason for any other problem (recursion, unknown dynamic, malformed response). */
  const problem = $derived(token && tokenState === 'undefined' && !addable ? tokenTitle(token, tokenState, context, field) : undefined);
  const editable = $derived(!!info && !info.secret && !info.prompt && scopeOfLayer(info.layer) !== null);
  const shownName = $derived(token?.kind === 'env' ? `process.env.${token.name}` : (token?.name ?? ''));

  /** Where a value of `layer` comes from: the active environment by name, else the layer's label. */
  function source(layer: VarLayer): string {
    return layer === 'environment' && active ? active.name : t(`var-card-layer-${layer}`);
  }

  // ---------------------------------------------------------------- scope picker

  /** The scopes offered, the active environment first; the item id names the scope. */
  const scopes = $derived([
    ...(active ? [{ id: `${uid}-environment`, label: active.name, scope: 'environment' as VarScope }] : []),
    { id: `${uid}-globals`, label: t('env-globals'), scope: 'globals' as VarScope },
  ]);
  let scope = $state<VarScope | null>(null);
  // Default once the snapshot is known; the user's choice is kept afterwards.
  const chosen = $derived(scope ?? ($snapshot ? (active ? 'environment' : 'globals') : null));
  const chosenLabel = $derived(scopes.find((s) => s.scope === chosen)?.label ?? '');
  let menuOpen = $state(false);
  let highlighted = $state(0);

  function openMenu() {
    highlighted = Math.max(0, scopes.findIndex((s) => s.scope === chosen));
    menuOpen = true;
  }

  function pick(next: VarScope) {
    scope = next;
    menuOpen = false;
  }

  function onScopeKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && menuOpen) {
      e.preventDefault();
      e.stopPropagation();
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

  // ---------------------------------------------------------------- writes

  let busy = $state(false);
  /** The value typed for a new variable, or the edited value of a defined one. */
  let value = $state('');
  /** The name first offered for the selection; the card is opened again for another one. */
  const suggested = () => (selection === undefined ? '' : suggestVariableName(selection));
  let name = $state(suggested());

  // An editable value starts as the stored one and follows it while not being edited.
  let editedFrom = $state<string | null>(null);
  $effect.pre(() => {
    const stored = editable ? (info?.value ?? '') : null;
    if (stored !== null && stored !== editedFrom) {
      editedFrom = stored;
      value = stored;
    }
  });

  const nameValid = $derived(/^[A-Za-z_][A-Za-z0-9_.-]*$/.test(name.trim()));
  const nameExists = $derived.by(() => {
    const snap = $snapshot;
    if (!snap || !nameValid) return false;
    const rows = chosen === 'globals' ? snap.globals : chosen === 'environment' ? (active?.variables ?? []) : [];
    return rows.some((r) => r.key === name.trim());
  });

  onMount(() => {
    if (!$snapshot) void env.load();
  });

  async function run(write: () => Promise<boolean>, after?: () => void) {
    if (busy) return;
    busy = true;
    try {
      if (!(await write())) return;
      after?.();
      await vars.reload(requestId);
      ondone?.();
    } finally {
      busy = false;
    }
  }

  function save(e?: Event) {
    e?.preventDefault();
    if (!info || value === (info.value ?? '')) return;
    void run(() => setVariableValue(info.layer, info.name, value));
  }

  function add(e: SubmitEvent) {
    e.preventDefault();
    if (!token || !chosen) return;
    void run(() => addVariable(token.name, value, chosen));
  }

  function addSelection(e: SubmitEvent) {
    e.preventDefault();
    const n = name.trim();
    if (selection === undefined || !chosen || !nameValid) return;
    void run(
      () => addVariable(n, selection, chosen),
      () => onreplace?.(n),
    );
  }

  /** Enter saves the edit; Escape drops it first, and with nothing to drop closes the card (host). */
  function onValueKey(e: KeyboardEvent) {
    if (e.key === 'Enter') return save(e);
    if (e.key !== 'Escape' || !info || value === (info.value ?? '')) return;
    e.preventDefault();
    e.stopPropagation();
    value = info.value ?? '';
  }
</script>

{#snippet scopePicker()}
  <div class="scope">
    <span id="var-card-scope-{uid}">{t('var-card-scope')}</span>
    <button
      type="button"
      class="btn pick"
      data-testid="var-card-scope"
      aria-haspopup="listbox"
      aria-expanded={menuOpen}
      aria-labelledby="var-card-scope-{uid} var-card-scope-value-{uid}"
      aria-activedescendant={menuOpen ? scopes[highlighted]?.id : undefined}
      disabled={!$snapshot}
      onclick={() => (menuOpen ? (menuOpen = false) : openMenu())}
      onkeydown={onScopeKey}
      onblur={() => (menuOpen = false)}
    >
      <span id="var-card-scope-value-{uid}">{chosenLabel}</span>
      <Icon name="chevron-down" size={12} />
    </button>
    {#if menuOpen}
      <Menu items={scopes} active={highlighted} label={t('var-card-scope')} onpick={(item) => pick(item.scope)} />
    {/if}
  </div>
{/snippet}

{#if selection !== undefined}
  <form
    class={['var-card', at && 'floating']}
    style:left={at && `${at.left}px`}
    style:top={at && `${at.top}px`}
    data-testid="var-card"
    aria-labelledby="var-card-title-{uid}"
    onsubmit={addSelection}
  >
    <p class="head" id="var-card-title-{uid}"><Icon name="plus" size={15} />{t('var-card-selection-title')}</p>
    <label>
      <span>{t('var-card-name')}</span>
      <TextField
        testid="var-card-name"
        bind:value={name}
        mono
        autocomplete="off"
        spellcheck="false"
        invalid={name.trim() !== '' && !nameValid}
        help={name.trim() !== '' && !nameValid
          ? t('var-card-name-invalid')
          : nameExists
            ? t('var-card-name-exists', { name: name.trim() })
            : undefined}
      />
    </label>
    <div class="line">
      <span>{t('var-card-value')}</span>
      <code class="card-value" data-testid="var-card-preview">{selection}</code>
    </div>
    {@render scopePicker()}
    <div class="foot">
      <Button type="submit" variant="default" testid="var-card-add" disabled={busy || !nameValid || !chosen}>{t('var-card-add')}</Button>
    </div>
  </form>
{:else if token}
  <div
    class={['var-card', at && 'floating']}
    style:left={at && `${at.left}px`}
    style:top={at && `${at.top}px`}
    role="group"
    data-testid="var-card"
    aria-label={t('var-card-label', { name: shownName })}
  >
    <p class="head"><code class="name" data-testid="var-card-name">{shownName}</code></p>
    {#if problem}
      <p class="problem" data-testid="var-card-problem"><Icon name="circle-alert" size={14} />{problem}</p>
    {:else if info}
      <div class="line">
        <span>{t('var-card-source')}</span>
        <span class="source" data-testid="var-card-source">
          {#if info.layer === 'environment' && active}<span class={['dotc', `env-${active.color ?? 'gray'}`]} aria-hidden="true"
            ></span>{/if}{source(info.layer)}
        </span>
      </div>
      {#if info.secret}
        <p class="hint" data-testid="var-card-secret"><Icon name="lock" size={14} />{t('template-secret-hint', { name: info.name })}</p>
      {:else if info.prompt}
        <p class="hint" data-testid="var-card-prompt">{t('template-prompt-hint')}</p>
      {:else if editable}
        <form class="edit" onsubmit={save}>
          <TextField
            testid="var-card-value-input"
            bind:value
            mono
            autocomplete="off"
            spellcheck="false"
            aria-label={t('var-card-value')}
            onkeydown={onValueKey}
          />
          <Button type="submit" testid="var-card-save" disabled={busy || value === (info.value ?? '')}>{t('var-card-save')}</Button>
        </form>
      {:else}
        <div class="line">
          <span>{t('var-card-value')}</span>
          {#if info.value}<code class="card-value" data-testid="var-card-value">{info.value}</code>{:else}<span class="hint"
              >{t('var-card-empty')}</span
            >{/if}
        </div>
      {/if}
    {:else if addable}
      <p class="problem" data-testid="var-card-undefined"><Icon name="circle-alert" size={14} />{t('var-card-undefined')}</p>
      <form class="add" onsubmit={add}>
        <label>
          <span>{t('var-card-value')}</span>
          <TextField testid="var-card-value-input" bind:value mono autocomplete="off" spellcheck="false" />
        </label>
        {@render scopePicker()}
        <div class="foot">
          <Button type="submit" variant="default" testid="var-card-add" disabled={busy || !chosen}>{t('var-card-add')}</Button>
        </div>
      </form>
    {:else if token.kind === 'dynamic'}
      <p class="hint">{t('var-card-dynamic')}</p>
    {:else if token.kind === 'env'}
      <p class="hint">{t('var-card-env')}</p>
    {:else if token.kind === 'response'}
      <p class="hint">{t('var-card-response', { name: token.name })}</p>
    {/if}
  </div>
{/if}

<style>
  /* A popover card floating under the token (or selection) it was opened from. */
  .var-card {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    min-inline-size: calc(var(--s8) * 6);
    max-inline-size: calc(var(--s8) * 10);
    padding: var(--s3);
    border-radius: var(--r-md);
    background: var(--bg-elev);
    box-shadow:
      inset 0 0 0 var(--hairline) var(--sep),
      var(--sh-pop);
    color: var(--fg);
    font-family: var(--font);
    font-size: var(--fs-chrome);
    white-space: normal;
    user-select: text;
  }
  /* Under the token of a native field, over the content. */
  .floating {
    position: fixed;
    z-index: var(--z-menu);
    margin-block-start: var(--s05);
  }
  .head,
  .problem,
  .hint {
    display: flex;
    align-items: center;
    gap: var(--s2);
    margin: 0;
  }
  .head {
    font-weight: var(--fw-semibold);
  }
  .problem :global(svg) {
    flex: none;
    color: var(--err);
  }
  .hint {
    color: var(--fg-2);
  }
  .name,
  .card-value {
    font-family: var(--mono);
    font-size: var(--fs-mono);
    overflow-wrap: anywhere;
  }
  .card-value {
    max-block-size: calc(var(--s8) * 2);
    overflow: auto;
  }
  label,
  .line,
  .scope,
  .add {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
  }
  .add {
    gap: var(--s2);
  }
  label > span,
  .line > span:first-child,
  .scope > span {
    color: var(--fg-2);
  }
  .source {
    display: flex;
    align-items: center;
    gap: var(--s1);
    min-inline-size: 0;
  }
  .scope {
    position: relative;
  }
  .pick {
    justify-content: space-between;
    gap: var(--s2);
  }
  .edit {
    display: flex;
    gap: var(--s2);
  }
  .edit > :global(:first-child) {
    flex: 1;
    min-inline-size: 0;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
  }
</style>
