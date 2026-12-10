<script lang="ts">
  import type { ClientCert, EffectiveSettings_Serialize, SettingsExplain_Serialize, SettingsLevel } from '../../bindings';
  import { t } from '../../i18n';
  import { formatNumber } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Switch from '../../ui/Switch.svelte';

  // Settings tab of request `id`: each effective value with the level it comes from, and a toggle that
  // sets (or clears) the value on the request itself.
  let { id }: { id: string } = $props();

  type Field = 'timeout_ms' | 'follow_redirects' | 'max_redirects' | 'verify_tls' | 'proxy' | 'client_cert';
  const FIELDS: Field[] = ['timeout_ms', 'follow_redirects', 'max_redirects', 'verify_tls', 'proxy', 'client_cert'];
  const BOOLEAN: Field[] = ['follow_redirects', 'verify_tls'];
  /** One row per setting; the redirect limit shows in the Follow redirects row. */
  const ROWS = FIELDS.filter((f) => f !== 'max_redirects');

  let explain = $state<SettingsExplain_Serialize | null>(null);
  /** Overrides switched on whose inherited value is empty: shown as inputs, written once filled in. */
  let editing = $state<Field[]>([]);

  $effect(() => {
    const current = id;
    explain = null;
    editing = [];
    ipc
      .call('settings_explain', { target: { Item: current } })
      .then((e) => {
        if (current === id) explain = e;
      })
      .catch((e) => notify.error(errorInfo(e)));
  });

  function kind(level: SettingsLevel): string {
    return typeof level === 'string' ? level : Object.keys(level)[0];
  }

  function sourceLabel(e: SettingsExplain_Serialize, level: SettingsLevel): string {
    const name = e.levels.find(([l]) => JSON.stringify(l) === JSON.stringify(level))?.[1] ?? '';
    return t(`body-settings-source-${kind(level).toLowerCase()}`, { name });
  }

  /** Settings stored on the request itself. */
  function own(e: SettingsExplain_Serialize): Record<string, unknown> {
    return { ...(e.levels.find(([l]) => kind(l) === 'Request')?.[2] ?? {}) };
  }

  function overridden(e: SettingsExplain_Serialize, field: Field): boolean {
    return kind(e.sources[field]) === 'Request' || editing.includes(field);
  }

  function display(field: Field, value: EffectiveSettings_Serialize[Field]): string {
    if (value === null || value === undefined) return t('body-settings-none');
    if (BOOLEAN.includes(field)) return t(value ? 'body-settings-on' : 'body-settings-off');
    if (field === 'timeout_ms') {
      return value === 0 ? t('body-settings-no-limit') : t('body-settings-ms', { value: formatNumber(value as number) });
    }
    if (field === 'client_cert') return (value as ClientCert).cert_path;
    return typeof value === 'number' ? formatNumber(value) : String(value);
  }

  /** The fields one row's override sets and clears: following redirects takes its limit along. */
  const together = (field: Field): Field[] => (field === 'follow_redirects' ? ['follow_redirects', 'max_redirects'] : [field]);

  async function set(field: Field, value: unknown, more: Partial<Record<Field, unknown>> = {}) {
    if (!explain) return;
    try {
      explain = await ipc.call('settings_set_level', {
        target: { Item: id },
        settings: { ...own(explain), [field]: value, ...more },
      });
      editing = editing.filter((f) => f !== field && !(f in more));
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  function toggle(e: SettingsExplain_Serialize, field: Field) {
    const [first, ...rest] = together(field);
    if (overridden(e, field)) {
      editing = editing.filter((f) => !together(field).includes(f));
      const mine = together(field).filter((f) => kind(e.sources[f]) === 'Request');
      if (mine.length) set(first, null, Object.fromEntries(rest.map((f) => [f, null])));
      return;
    }
    const value = e.effective[first];
    if (value === null || value === undefined) editing = [...editing, field];
    else set(first, value, Object.fromEntries(rest.map((f) => [f, e.effective[f]])));
  }

  function setCert(current: ClientCert | null | undefined, part: 'cert_path' | 'key_path', value: string) {
    const cert = { cert_path: current?.cert_path ?? '', key_path: current?.key_path ?? '', [part]: value.trim() };
    set('client_cert', cert.cert_path || cert.key_path ? cert : null);
  }
</script>

<!-- The redirect limit belongs to following redirects: it shares the row and its override, and reads on
     from the row's value ("On, max 10") unless the request sets it. -->
{#snippet limit(e: SettingsExplain_Serialize)}
  {@const max = e.effective.max_redirects}
  {@const maxLabel = t('body-settings-field-max-redirects')}
  {@const own = overridden(e, 'max_redirects')}
  <span
    class="max"
    class:own
    class:cap={!own}
    data-testid="setting-row"
    data-field="max_redirects"
    data-source={kind(e.sources.max_redirects).toLowerCase()}
    title="{maxLabel}: {sourceLabel(e, e.sources.max_redirects)}"
  >
    {#if own}
      <input
        type="number"
        min="0"
        aria-label={maxLabel}
        value={max}
        onchange={(ev) => set('max_redirects', Math.max(0, Math.round(ev.currentTarget.valueAsNumber || 0)))}
      />
    {:else}
      {t('body-settings-max', { value: formatNumber(max ?? 0) })}
    {/if}
  </span>
{/snippet}

<section class="settings" data-testid="request-settings" aria-label={t('body-settings-label')}>
  {#if explain}
    {@const e = explain}
    <Card>
      {#each ROWS as field (field)}
        {@const value = e.effective[field]}
        {@const on = overridden(e, field)}
        {@const label = t(`body-settings-field-${field.replaceAll('_', '-')}`)}
        <FormRow
          {label}
          hint={sourceLabel(e, e.sources[field])}
          testid="setting-row"
          data-field={field}
          data-source={kind(e.sources[field]).toLowerCase()}
          data-overridden={on || undefined}
          highlight={on}
        >
          <div class="value">
            {#if !on}
              <span class="cap"
                >{display(field, value)}{#if field === 'follow_redirects' && !overridden(e, 'max_redirects')}{@render limit(e)}{/if}</span
              >
            {:else if BOOLEAN.includes(field)}
              <Switch {label} checked={Boolean(value)} onchange={(ev) => set(field, ev.currentTarget.checked)} />
            {:else if field === 'client_cert'}
              {@const cert = value as ClientCert | null}
              <input
                aria-label={t('body-settings-cert-path')}
                placeholder={t('body-settings-cert-path')}
                value={cert?.cert_path ?? ''}
                onchange={(ev) => setCert(cert, 'cert_path', ev.currentTarget.value)}
              />
              <input
                aria-label={t('body-settings-key-path')}
                placeholder={t('body-settings-key-path')}
                value={cert?.key_path ?? ''}
                onchange={(ev) => setCert(cert, 'key_path', ev.currentTarget.value)}
              />
            {:else if field === 'proxy'}
              <input
                aria-label={label}
                placeholder={t('body-settings-proxy-placeholder')}
                value={value ?? ''}
                onchange={(ev) => set(field, ev.currentTarget.value.trim() || null)}
              />
            {:else}
              <input
                type="number"
                min="0"
                aria-label={label}
                {value}
                onchange={(ev) => set(field, Math.max(0, Math.round(ev.currentTarget.valueAsNumber || 0)))}
              />
            {/if}
            {#if field === 'follow_redirects' && (on || overridden(e, 'max_redirects'))}{@render limit(e)}{/if}
          </div>
          <Button testid="setting-override" data-field={field} onclick={() => toggle(e, field)}
            >{t(on ? 'body-settings-reset' : 'body-settings-override')}</Button
          >
        </FormRow>
      {/each}
    </Card>
  {/if}
</section>

<style>
  .settings {
    padding: calc(var(--s1) * 3.5);
    overflow: auto;
  }
  .value {
    display: flex;
    gap: var(--s2);
    align-items: center;
    min-inline-size: 0;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .max.own {
    display: contents;
  }
  .value input:not([type='checkbox']) {
    inline-size: calc(var(--s8) * 4);
    min-inline-size: 0;
    box-sizing: border-box;
  }
</style>
