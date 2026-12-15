<script lang="ts">
  import { untrack } from 'svelte';
  import type { Auth, VariableContext } from '../../bindings';
  import { t } from '../../i18n';
  import { isMac } from '../../shortcuts';
  import { pluginCatalog } from '../../stores/plugins';
  import { openExtensions } from '../../stores/templates';
  import { tokenizeTemplate } from '../../template-tokens';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Icon from '../../ui/Icon.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';
  import {
    AUTH_TYPES,
    FIELDS,
    PLUGIN_SEPARATOR,
    authTypeLabel,
    fieldPatch,
    fieldValue,
    pluginAuthState,
    pluginAuthType,
    pluginTypeValue,
    slug,
    startAuth,
    type AuthType,
    type FieldDef,
  } from './auth-fields';
  import OAuth2Panel from './OAuth2Panel.svelte';

  // Auth of a request (or, with `container`, of a collection/folder: no Inherit there), as one card:
  // the Inherit switch (requests only), the kind pop-up, then that kind's fields, secrets masked.
  // After the built-in kinds the pop-up lists the auth types of enabled plugins, whose fields come from
  // the plugin's manifest. A plugin auth whose plugin is not installed or not enabled keeps its fields
  // editable as written, under a banner that opens Extensions on the plugins.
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
  /** The plugin auth shown, if any. */
  const plugin = $derived(current.type === 'plugin' ? (current as unknown as { plugin: string; auth_type: string; fields?: Record<string, string> }) : null);
  const pluginType = $derived(plugin ? pluginAuthType($pluginCatalog, plugin.plugin, plugin.auth_type) : undefined);
  const pluginState = $derived(plugin ? pluginAuthState($pluginCatalog, plugin.plugin, plugin.auth_type) : null);
  const typeValue = $derived(plugin ? pluginTypeValue(plugin.plugin, plugin.auth_type) : current.type);
  const types = $derived.by(() => {
    const builtIn: { value: string; label: string; disabled?: boolean; testid?: string }[] = (
      container ? AUTH_TYPES.filter((k) => k !== 'inherit') : AUTH_TYPES
    ).map((value) => ({ value, label: authTypeLabel(value) }));
    const plugins = ($pluginCatalog?.auth_types ?? []).map((a) => ({
      value: pluginTypeValue(a.plugin, a.auth_type),
      label: t('auth-type-plugin', { label: a.label }),
    }));
    const missing =
      plugin && !pluginType
        ? [{ value: typeValue, label: t('auth-type-plugin-missing', { plugin: plugin.plugin, auth_type: plugin.auth_type }), disabled: true, testid: 'auth-plugin-missing' }]
        : [];
    return plugins.length + missing.length > 0 ? [...builtIn, PLUGIN_SEPARATOR, ...plugins, ...missing] : builtIn;
  });
  /** The plugin auth's fields: the manifest's, or the ones written in the model when it is unknown
      (all masked then, since nothing says which hold secrets). */
  const pluginFields = $derived(
    !plugin
      ? []
      : pluginType
        ? pluginType.fields.map((f) => ({ key: f.key, label: f.label, secret: f.secret === true, placeholder: f.placeholder ?? undefined, raw: false }))
        : Object.keys(plugin.fields ?? {}).map((key) => ({ key, label: key, secret: true, placeholder: undefined, raw: true })),
  );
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

  function chooseType(value: string) {
    if (value === typeValue) return;
    const a = $pluginCatalog?.auth_types.find((x) => pluginTypeValue(x.plugin, x.auth_type) === value);
    commit(a ? ({ type: 'plugin', plugin: a.plugin, auth_type: a.auth_type, fields: {} } as Auth) : startAuth(value as AuthType));
  }

  function setPluginField(key: string, value: string) {
    const fields = plugin?.fields ?? {};
    if ((fields[key] ?? '') === value) return;
    commit({ ...model, fields: { ...fields, [key]: value } } as unknown as Auth);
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

  /** Where a secret field's `value` lives when it is only a reference to a secret variable. */
  function secretHint(value: string): string | undefined {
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

{#snippet input(key: string, value: string, secret: boolean, placeholder: string | undefined, labelId: string, testid: string, onset: (v: string) => void)}
  <span class="tf mono" class:masked={secret && value.includes('{{')} class:drawn={!secret}>
    <TextField
      mono
      {testid}
      data-key={key}
      data-field={key}
      aria-labelledby={labelId}
      type={secret ? 'password' : 'text'}
      spellcheck="false"
      autocomplete="off"
      {placeholder}
      {value}
      onchange={(e) => onset(e.currentTarget.value)}
    />
    <TemplateOverlay {value} {context} field={{ type: 'auth', key }} draw={!secret} />
  </span>
{/snippet}

{#snippet row(field: FieldDef)}
  {@const labelId = `${uid}-${field.key}`}
  {@const label = t(`auth-field-${slug(field.key)}`)}
  <FormRow {label} hint={field.control === 'secret' ? secretHint(text(field)) : undefined} id={labelId} grow={field.control !== 'check' && field.control !== 'select'}>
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
      {@render input(
        field.key,
        text(field),
        field.control === 'secret',
        field.optional ? t('auth-optional') : undefined,
        labelId,
        'auth-field',
        (v) => set(field, v),
      )}
    {/if}
  </FormRow>
{/snippet}

<div class="auth" data-testid="auth-editor">
  {#if plugin && pluginState}
    <div class="banner" role="status" data-testid="auth-plugin-banner">
      <span class="banner-icon" aria-hidden="true"><Icon name="triangle-alert" size={14} /></span>
      <span class="banner-text">{t('auth-plugin-banner', { state: pluginState, plugin: plugin.plugin })}</span>
      <span class="banner-open">
        <Button variant="plain" size="sm" testid="auth-plugin-banner-open" onclick={() => openExtensions('plugins')}>{t('auth-plugin-banner-open')}</Button>
      </span>
    </div>
  {/if}
  <Card>
    {#if !container}
      <FormRow label={inheritLabel} hint={t(inheriting ? 'auth-inherit-on' : 'auth-inherit-off')}>
        <Switch checked={inheriting} label={inheritLabel} testid="auth-inherit" onchange={(e) => chooseType(e.currentTarget.checked ? 'inherit' : 'none')} />
      </FormRow>
    {/if}
    <FormRow label={t('auth-type')} id="{uid}-type">
      <span class="choice">
        <PopUp testid="auth-type" value={typeValue} options={types} aria-labelledby="{uid}-type" onchange={chooseType} />
      </span>
    </FormRow>
    {#each fields as field (field.key)}{@render row(field)}{/each}
    {#each pluginFields as f (f.key)}
      {@const labelId = `${uid}-plugin-${f.key}`}
      {@const value = plugin?.fields?.[f.key] ?? ''}
      <FormRow label={f.label} hint={f.secret ? secretHint(value) : undefined} id={labelId} grow>
        {@render input(f.key, value, f.secret, f.placeholder, labelId, f.raw ? 'auth-plugin-raw-field' : 'auth-field', (v) => setPluginField(f.key, v))}
      </FormRow>
    {/each}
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
  /* The plugin is missing or off: text in --fg on the soft warning fill, the icon in --warn. */
  .banner {
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: var(--s2) var(--s3);
    border-radius: var(--r-md);
    font-size: var(--fs-small);
    color: var(--fg);
    background: var(--warn-soft);
    box-shadow: inset 0 0 0 var(--hairline) var(--sep);
  }
  .banner-icon {
    flex: none;
    display: flex;
    color: var(--warn);
  }
  .banner-text {
    flex: 1;
    min-inline-size: 0;
  }
  .banner-open {
    flex: none;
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
