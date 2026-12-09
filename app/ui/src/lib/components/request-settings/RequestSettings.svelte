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

  async function set(field: Field, value: unknown) {
    if (!explain) return;
    try {
      explain = await ipc.call('settings_set_level', {
        target: { Item: id },
        settings: { ...own(explain), [field]: value },
      });
      editing = editing.filter((f) => f !== field);
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  function toggle(e: SettingsExplain_Serialize, field: Field) {
    if (overridden(e, field)) {
      editing = editing.filter((f) => f !== field);
      if (kind(e.sources[field]) === 'Request') set(field, null);
      return;
    }
    const value = e.effective[field];
    if (value === null || value === undefined) editing = [...editing, field];
    else set(field, value);
  }

  function setCert(current: ClientCert | null | undefined, part: 'cert_path' | 'key_path', value: string) {
    const cert = { cert_path: current?.cert_path ?? '', key_path: current?.key_path ?? '', [part]: value.trim() };
    set('client_cert', cert.cert_path || cert.key_path ? cert : null);
  }
</script>

<section class="settings" data-testid="request-settings" aria-label={t('body-settings-label')}>
  {#if explain}
    {@const e = explain}
    <Card>
      {#each FIELDS as field (field)}
        {@const value = e.effective[field]}
        {@const on = overridden(e, field)}
        {@const label = t(`body-settings-field-${field.replaceAll('_', '-')}`)}
        <FormRow {label}>
          <div class="control" data-testid="setting-row" data-field={field} data-source={kind(e.sources[field]).toLowerCase()}>
                        <div class="value">
              {#if !on}
                <span class="shown">{display(field, value)}</span>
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
            </div>
            <span class="source">{sourceLabel(e, e.sources[field])}</span>
            <Button size="sm" testid="setting-override" data-field={field} onclick={() => toggle(e, field)}
              >{t(on ? 'body-settings-reset' : 'body-settings-override')}</Button
            >
          </div>
        </FormRow>
      {/each}
    </Card>
  {/if}
</section>

<style>
  .settings {
    padding: var(--s3) var(--s3) var(--s6);
    overflow: auto;
  }
  .control {
    display: flex;
    gap: var(--s2);
    align-items: center;
    min-inline-size: 0;
  }
  .value {
    display: flex;
    gap: var(--s2);
    align-items: center;
    min-inline-size: 0;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .source {
    color: var(--fg-2);
    font-size: var(--fs-small);
    white-space: nowrap;
  }
  .value input:not([type='checkbox']) {
    inline-size: calc(var(--s8) * 4);
    min-inline-size: 0;
    box-sizing: border-box;
  }
</style>
