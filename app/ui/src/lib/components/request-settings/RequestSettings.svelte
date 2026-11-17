<script lang="ts">
  import type { ClientCert, EffectiveSettings_Serialize, SettingsExplain_Serialize, SettingsLevel } from '../../bindings';
  import { t } from '../../i18n';
  import { formatNumber } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';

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
      .catch((e) => toasts.error(errorInfo(e)));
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
      toasts.error(errorInfo(e));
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

<section class="settings data-table-scroll" data-testid="request-settings" aria-label={t('body-settings-label')}>
  {#if explain}
    {@const e = explain}
    <table class="data-table">
      <thead>
        <tr>
          <th scope="col">{t('body-settings-col-name')}</th>
          <th scope="col" class="value-col">{t('body-settings-col-value')}</th>
          <th scope="col">{t('body-settings-col-source')}</th>
          <th scope="col"><span class="visually-hidden">{t('body-settings-col-action')}</span></th>
        </tr>
      </thead>
      <tbody>
        {#each FIELDS as field (field)}
          {@const value = e.effective[field]}
          {@const on = overridden(e, field)}
          <tr data-testid="setting-row" data-field={field} data-source={kind(e.sources[field]).toLowerCase()}>
            <th scope="row">{t(`body-settings-field-${field.replaceAll('_', '-')}`)}</th>
            <td class="value-col">
              <div class="value">
                {#if !on}
                  {display(field, value)}
                {:else if BOOLEAN.includes(field)}
                  <label class="check">
                    <input
                      type="checkbox"
                      checked={Boolean(value)}
                      onchange={(ev) => set(field, ev.currentTarget.checked)}
                    />
                    {display(field, value)}
                  </label>
                {:else if field === 'client_cert'}
                  {@const cert = value as ClientCert | null}
                  <input
                    placeholder={t('body-settings-cert-path')}
                    value={cert?.cert_path ?? ''}
                    onchange={(ev) => setCert(cert, 'cert_path', ev.currentTarget.value)}
                  />
                  <input
                    placeholder={t('body-settings-key-path')}
                    value={cert?.key_path ?? ''}
                    onchange={(ev) => setCert(cert, 'key_path', ev.currentTarget.value)}
                  />
                {:else if field === 'proxy'}
                  <input
                    placeholder={t('body-settings-proxy-placeholder')}
                    value={value ?? ''}
                    onchange={(ev) => set(field, ev.currentTarget.value.trim() || null)}
                  />
                {:else}
                  <input
                    type="number"
                    min="0"
                    value={value}
                    onchange={(ev) => set(field, Math.max(0, Math.round(ev.currentTarget.valueAsNumber || 0)))}
                  />
                {/if}
              </div>
            </td>
            <td class="chrome source">{sourceLabel(e, e.sources[field])}</td>
            <td class="chrome action">
              <button type="button" class="subtle" data-testid="setting-override" data-field={field} onclick={() => toggle(e, field)}
                >{t(on ? 'body-settings-inherit' : 'body-settings-override')}</button
              >
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</section>

<style>
  .settings {
    padding: var(--space-5) var(--space-5) var(--space-7);
  }
  /* Rows hold inputs once overridden: centre every cell on the row so labels line up with fields. */
  th,
  td {
    vertical-align: middle;
  }
  /* The value column takes the room left by the others; its inputs size to it, not to their own width. */
  .value-col {
    inline-size: 100%;
  }
  .value {
    display: flex;
    gap: var(--space-4);
    align-items: center;
    min-inline-size: 0;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .value input:not([type='checkbox']) {
    flex: 1;
    inline-size: 0;
    min-inline-size: calc(var(--space-8) * 2.5);
    padding-block: 0;
    block-size: var(--size-control);
    box-sizing: border-box;
    font-family: inherit;
  }
  .check {
    display: inline-flex;
    gap: var(--space-3);
    align-items: center;
  }
  /* Source and action are chrome, not data: UI font, one line; a pane too narrow scrolls sideways. */
  .chrome {
    font-family: var(--font-ui);
    white-space: nowrap;
  }
  .source {
    color: var(--color-text-muted);
  }
  .action {
    text-align: end;
  }
</style>
