<script lang="ts">
  import type { Auth, VariableContext } from '../../bindings';
  import { t } from '../../i18n';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';
  import { AUTH_TYPES, FIELDS, authTypeLabel, slug, startAuth, type AuthType, type FieldDef } from './auth-fields';

  // Auth of a request (or, with `container`, of a collection/folder: no Inherit there). The kind is
  // chosen in `auth-type`; its fields follow, secrets masked. Every change hands the whole new auth
  // to `onchange`; the model is the engine's, nothing here resolves templates. `context` colours
  // `{{…}}` tokens when the owner has one.
  let {
    auth,
    container = false,
    context = null,
    onchange,
  }: { auth: Auth; container?: boolean; context?: VariableContext | null; onchange: (a: Auth) => void } = $props();

  /** What is shown: the last change made here until the owner hands back a new `auth`. */
  let current = $derived(auth);
  const model = $derived(current as unknown as Record<string, unknown>);
  const types = $derived(container ? AUTH_TYPES.filter((k) => k !== 'inherit') : AUTH_TYPES);
  const fields = $derived((FIELDS[current.type] ?? []).filter((f) => !f.when || f.when(model)));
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

  function text(field: FieldDef): string {
    const v = model[field.key];
    return typeof v === 'string' ? v : '';
  }

  function optionLabel(field: FieldDef, value: string): string {
    if (value === '') return t('auth-option-auto');
    return field.raw ? value : t(`auth-option-${slug(field.key)}-${slug(value)}`);
  }
</script>

<div class="auth" data-testid="auth-editor">
  <label class="row">
    <span class="label">{t('auth-type')}</span>
    <select data-testid="auth-type" value={current.type} onchange={(e) => chooseType(e.currentTarget.value as AuthType)}>
      {#each types as type (type)}
        <option value={type}>{authTypeLabel(type)}</option>
      {/each}
    </select>
  </label>

  {#if fields.length > 0}
    <div class="fields">
      {#each fields as field (field.key)}
        {@const id = `auth-${uid}-${field.key}`}
        <div class="row" data-testid="auth-field" data-key={field.key}>
          {#if field.control === 'check'}
            <span class="label"></span>
            <label class="check">
              <input type="checkbox" checked={model[field.key] === true} onchange={(e) => set(field, e.currentTarget.checked)} />
              {t(`auth-field-${slug(field.key)}`)}
            </label>
          {:else}
            <label class="label" for={id}>{t(`auth-field-${slug(field.key)}`)}</label>
            {#if field.control === 'select'}
              <select {id} value={text(field)} onchange={(e) => set(field, e.currentTarget.value)}>
                {#each field.options ?? [] as option (option)}
                  <option value={option}>{optionLabel(field, option)}</option>
                {/each}
              </select>
            {:else if field.control === 'area'}
              <textarea
                {id}
                rows="4"
                spellcheck="false"
                placeholder={field.optional ? t('auth-optional') : undefined}
                value={text(field)}
                onchange={(e) => set(field, e.currentTarget.value)}
              ></textarea>
            {:else}
              {@const secret = field.control === 'secret'}
              <span class="box" class:masked={secret && text(field).includes('{{')}>
                <input
                  {id}
                  type={secret ? 'password' : 'text'}
                  spellcheck="false"
                  autocomplete="off"
                  placeholder={field.optional ? t('auth-optional') : undefined}
                  value={text(field)}
                  onchange={(e) => set(field, e.currentTarget.value)}
                />
                <TemplateOverlay value={text(field)} {context} field={{ type: 'auth', key: field.key }} />
              </span>
            {/if}
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .auth {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  /* Label column, then the control; narrow panes stack them. */
  .row {
    display: grid;
    grid-template-columns: minmax(calc(var(--space-8) * 3), max-content) minmax(0, 1fr);
    gap: var(--space-2) var(--space-5);
    align-items: center;
    max-inline-size: calc(var(--space-8) * 18);
  }
  .label {
    color: var(--color-text-muted);
    font-size: var(--font-size-chrome);
  }
  select,
  textarea,
  .box {
    min-inline-size: 0;
  }
  textarea {
    font-family: var(--editor-font);
    resize: vertical;
  }
  /* Same box as the input so the template overlay draws its tokens where the text is. */
  .box {
    position: relative;
    display: flex;
    font-family: var(--editor-font);
  }
  .box input {
    flex: 1;
    min-inline-size: 0;
    font-family: var(--editor-font);
  }
  /* A masked value made of `{{…}}` references: the overlay shows the references, not the dots. */
  .box.masked input {
    color: transparent;
    caret-color: var(--color-text);
  }
  .check {
    display: inline-flex;
    gap: var(--space-3);
    align-items: center;
  }
  .check input {
    margin: 0;
    accent-color: var(--color-accent);
  }
</style>
