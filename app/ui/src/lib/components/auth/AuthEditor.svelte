<script lang="ts">
  import { untrack } from 'svelte';
  import type { Auth, VariableContext } from '../../bindings';
  import { t } from '../../i18n';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';
  import TemplateOverlay from '../template/TemplateOverlay.svelte';
  import { AUTH_TYPES, FIELDS, authTypeLabel, slug, startAuth, type AuthType, type FieldDef } from './auth-fields';

  // Auth of a request (or, with `container`, of a collection/folder: no Inherit there), as one card:
  // the Inherit switch (requests only), the kind pop-up, then that kind's fields, secrets masked.
  // Every change hands the whole new auth to `onchange`; the model is the engine's, nothing here
  // resolves templates. `context` colours `{{…}}` tokens when the owner has one.
  let {
    auth,
    container = false,
    context = null,
    onchange,
  }: { auth: Auth; container?: boolean; context?: VariableContext | null; onchange: (a: Auth) => void } = $props();

  /** The owner's auth as text: a new object with the same content is no change. */
  const handed = $derived(JSON.stringify(auth));
  /** What is shown: the last change made here until the owner hands back a different `auth`. */
  let current = $derived.by(() => (void handed, untrack(() => auth)));
  const model = $derived(current as unknown as Record<string, unknown>);
  const types = $derived((container ? AUTH_TYPES.filter((k) => k !== 'inherit') : AUTH_TYPES).map((value) => ({ value, label: authTypeLabel(value) })));
  const fields = $derived((FIELDS[current.type] ?? []).filter((f) => !f.when || f.when(model)));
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

  function text(field: FieldDef): string {
    const v = model[field.key];
    return typeof v === 'string' ? v : '';
  }

  function options(field: FieldDef) {
    return (field.options ?? []).map((value) => ({
      value,
      label: value === '' ? t('auth-option-auto') : field.raw ? value : t(`auth-option-${slug(field.key)}-${slug(value)}`),
    }));
  }
</script>

<div class="auth" data-testid="auth-editor">
  <Card>
    {#if !container}
      <FormRow label={t('auth-inherit')} hint={t(inheriting ? 'auth-inherit-on' : 'auth-inherit-off')}>
        <Switch
          checked={inheriting}
          label={t('auth-inherit')}
          testid="auth-inherit"
          onchange={(e) => chooseType(e.currentTarget.checked ? 'inherit' : 'none')}
        />
      </FormRow>
    {/if}
    <FormRow label={t('auth-type')} id="{uid}-type">
      <PopUp testid="auth-type" value={current.type} options={types} aria-labelledby="{uid}-type" onchange={chooseType} />
    </FormRow>

    {#each fields as field (field.key)}
      {@const labelId = `${uid}-${field.key}`}
      {@const label = t(`auth-field-${slug(field.key)}`)}
      <FormRow {label} id={labelId}>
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
          <PopUp
            testid="auth-field"
            data-key={field.key}
            data-field={field.key}
            aria-labelledby={labelId}
            value={text(field)}
            options={options(field)}
            onchange={(v) => set(field, v)}
          />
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
          <span class="tf mono" class:masked={secret && text(field).includes('{{')}>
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
            <TemplateOverlay value={text(field)} {context} field={{ type: 'auth', key: field.key }} />
          </span>
        {/if}
      </FormRow>
    {/each}
  </Card>
</div>

<style>
  .auth {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
    max-inline-size: calc(var(--s8) * 20);
  }
  /* Controls take the room right of the label; a narrow pane wraps them under it. */
  .auth :global(.frow > .pop),
  .auth :global(.frow > textarea),
  .tf {
    flex: 1 1 calc(var(--s8) * 8);
    min-inline-size: 0;
  }
  /* The input's box, so the template overlay draws its tokens where the text is. */
  .tf {
    position: relative;
    display: flex;
  }
  .tf :global(.input) {
    flex: 1;
    min-inline-size: 0;
  }
  /* A masked value made of `{{…}}` references: the overlay shows the references, not the dots. */
  .tf.masked :global(.input) {
    color: transparent;
    caret-color: var(--fg);
  }
</style>
