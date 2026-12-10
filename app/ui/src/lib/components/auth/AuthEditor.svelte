<script lang="ts">
  import { untrack } from 'svelte';
  import type { Auth, VariableContext } from '../../bindings';
  import { t } from '../../i18n';
  import { isMac } from '../../shortcuts';
  import { tokenizeTemplate } from '../../template-tokens';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';
  import { AUTH_TYPES, FIELDS, authTypeLabel, fieldPatch, fieldValue, slug, startAuth, type AuthType, type FieldDef } from './auth-fields';
  import OAuth2Panel from './OAuth2Panel.svelte';

  // Auth of a request (or, with `container`, of a collection/folder: no Inherit there), as one card:
  // the Inherit switch (requests only), the kind pop-up, then that kind's fields, secrets masked.
  // Every change hands the whole new auth to `onchange`; the model is the engine's, nothing here
  // resolves templates. `context` colours `{{…}}` tokens when the owner has one, and names the
  // keychain under a secret field that only references a secret variable. `parent` names the
  // folder or collection the Inherit switch refers to. With `tokenOwner`, an OAuth 2.0 auth shows
  // that owner's token card. The Token options button under it opens the token request's finer settings.
  let {
    auth,
    container = false,
    context = null,
    parent = null,
    tokenOwner,
    onchange,
  }: {
    auth: Auth;
    container?: boolean;
    context?: VariableContext | null;
    parent?: { kind: 'folder' | 'collection'; name: string } | null;
    tokenOwner?: string;
    onchange: (a: Auth) => void;
  } = $props();

  /** The owner's auth as text: a new object with the same content is no change. */
  const handed = $derived(JSON.stringify(auth));
  /** What is shown: the last change made here until the owner hands back a different `auth`. */
  let current = $derived.by(() => (void handed, untrack(() => auth)));
  const model = $derived(current as unknown as Record<string, unknown>);
  const types = $derived((container ? AUTH_TYPES.filter((k) => k !== 'inherit') : AUTH_TYPES).map((value) => ({ value, label: authTypeLabel(value) })));
  const shown = $derived((FIELDS[current.type] ?? []).filter((f) => !f.when || f.when(model)));
  const fields = $derived(shown.filter((f) => !f.advanced));
  const advanced = $derived(shown.filter((f) => f.advanced));
  let optionsOpen = $state(false);
  const inheritLabel = $derived(
    parent ? t('auth-inherit-from', { kind: t(parent.kind === 'folder' ? 'auth-owner-folder' : 'auth-owner-collection'), name: parent.name }) : t('auth-inherit'),
  );
  const inheriting = $derived(current.type === 'inherit');
  const uid = $props.id();

  function commit(next: Auth) {
    current = next;
    onchange(next);
  }

  function chooseType(type: AuthType) {
    if (type !== current.type) commit(startAuth(type));
  }

  function set(field: FieldDef, value: string | boolean) {
    if (model[field.key] === value || (field.optional && value === '' && model[field.key] == null)) return;
    const next: Record<string, unknown> = { ...model, [field.key]: value };
    if (field.optional && value === '') delete next[field.key];
    commit(next as unknown as Auth);
  }

  function choose(field: FieldDef, value: string) {
    const patch = fieldPatch(current.type, field.key, value);
    if (Object.entries(patch).every(([k, v]) => model[k] === v)) return;
    commit({ ...model, ...patch } as unknown as Auth);
  }

  function text(field: FieldDef): string {
    const v = model[field.key];
    return typeof v === 'string' ? v : '';
  }

  /** Where a secret field's value lives when it is only a reference to a secret variable. */
  function secretHint(field: FieldDef): string | undefined {
    if (field.control !== 'secret') return undefined;
    const value = text(field);
    const [token, ...rest] = tokenizeTemplate(value);
    if (!token || rest.length > 0 || token.kind !== 'variable' || token.start !== 0 || token.end !== value.length) return undefined;
    const secret = context?.variables.some((v) => v.name === token.name && v.secret);
    return secret ? t(isMac() ? 'auth-secret-keychain-mac' : 'auth-secret-keychain') : undefined;
  }

  function options(field: FieldDef) {
    return (field.options ?? []).map((value) => ({
      value,
      label: value === '' ? t('auth-option-auto') : field.raw ? value : t(`auth-option-${slug(field.key)}-${slug(value)}`),
    }));
  }
</script>

{#snippet row(field: FieldDef)}
  {@const labelId = `${uid}-${field.key}`}
  {@const label = t(`auth-field-${slug(field.key)}`)}
  <FormRow {label} hint={secretHint(field)} id={labelId} grow={field.control !== 'check' && field.control !== 'select'}>
    {#if field.control === 'check'}
      <Switch
        checked={model[field.key] === true}
        {label}
        testid="auth-field"
        data-key={field.key}
        data-field={field.key}
        onchange={(e) => set(field, e.currentTarget.checked)}
      />
    {:else if field.control === 'select'}
      <span class="choice">
        <PopUp
          testid="auth-field"
          data-key={field.key}
          data-field={field.key}
          aria-labelledby={labelId}
          value={fieldValue(current.type, field.key, model)}
          options={options(field)}
          onchange={(v) => choose(field, v)}
        />
      </span>
    {:else if field.control === 'area'}
      <textarea
        class="input mono"
        data-testid="auth-field"
        data-key={field.key}
        data-field={field.key}
        aria-labelledby={labelId}
        rows="4"
        spellcheck="false"
        placeholder={field.optional ? t('auth-optional') : undefined}
        value={text(field)}
        onchange={(e) => set(field, e.currentTarget.value)}
      ></textarea>
    {:else}
      {@const secret = field.control === 'secret'}
      <span class="tf mono" class:masked={secret && text(field).includes('{{')} class:drawn={!secret}>
        <TextField
          mono
          testid="auth-field"
          data-key={field.key}
          data-field={field.key}
          aria-labelledby={labelId}
          type={secret ? 'password' : 'text'}
          spellcheck="false"
          autocomplete="off"
          placeholder={field.optional ? t('auth-optional') : undefined}
          value={text(field)}
          onchange={(e) => set(field, e.currentTarget.value)}
        />
        <TemplateOverlay value={text(field)} {context} field={{ type: 'auth', key: field.key }} draw={!secret} />
      </span>
    {/if}
  </FormRow>
{/snippet}

<div class="auth" data-testid="auth-editor">
  <Card>
    {#if !container}
      <FormRow label={inheritLabel} hint={t(inheriting ? 'auth-inherit-on' : 'auth-inherit-off')}>
        <Switch checked={inheriting} label={inheritLabel} testid="auth-inherit" onchange={(e) => chooseType(e.currentTarget.checked ? 'inherit' : 'none')} />
      </FormRow>
    {/if}
    <FormRow label={t('auth-type')} id="{uid}-type">
      <span class="choice">
        <PopUp testid="auth-type" value={current.type} options={types} aria-labelledby="{uid}-type" onchange={chooseType} />
      </span>
    </FormRow>
    {#each fields as field (field.key)}{@render row(field)}{/each}
  </Card>
  {#if current.type === 'oauth2' && tokenOwner}
    <OAuth2Panel ownerId={tokenOwner} autoRefresh={model.auto_refresh === true} />
  {/if}
  {#if advanced.length > 0}
    <span class="more">
      <Button variant="plain" size="sm" testid="auth-token-options" aria-expanded={optionsOpen} onclick={() => (optionsOpen = !optionsOpen)}
        >{t('auth-token-options')}</Button
      >
    </span>
    {#if optionsOpen}
      <Card testid="auth-token-options-card" aria-label={t('auth-token-options')}>
        {#each advanced as field (field.key)}{@render row(field)}{/each}
      </Card>
    {/if}
  {/if}
</div>

<style>
  .auth {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
  }
  /* Pop-ups take their content's width from a common minimum, at the row's end. */
  .choice {
    display: flex;
    margin-inline-start: auto;
  }
  .choice > :global(*) {
    min-inline-size: calc(var(--s1) * 55);
  }
  .more {
    align-self: flex-start;
  }
  /* The input's box, so the template overlay draws its tokens where the text is. */
  .tf {
    position: relative;
    display: flex;
  }
  /* The field has no border (its edge is a shadow), so the overlay's text box starts at its edge. */
  .tf > :global(.overlay) {
    inset: 0;
  }
  .tf > :global(input) {
    flex: 1;
    min-inline-size: 0;
  }
  /* A masked value made of `{{…}}` references: the overlay shows the references, not the dots.
     Any other text field: the overlay draws the text; the input keeps its caret and selection. */
  .tf.masked > :global(input),
  .tf.drawn > :global(input) {
    color: transparent;
    caret-color: var(--fg);
  }
</style>
