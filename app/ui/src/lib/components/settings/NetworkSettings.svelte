<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import type { HostClientCert_Serialize, NetworkSettings_Serialize, ProxyMode, SecretScope } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import type { UserSettings } from '../../stores/settings';
  import { toasts } from '../../stores/toasts';

  // Settings › Network: proxy mode, NO_PROXY, PAC, extra CAs and client certificates per host. Every
  // change goes to `onchange`; the proxy password and PKCS#12 passphrases go to the secret store only.
  let { settings, onchange }: { settings: UserSettings; onchange: (n: NetworkSettings_Serialize) => void } = $props();

  const MODES: ProxyMode[] = ['off', 'system', 'manual', 'pac'];

  // Settings files written before network settings existed have no `network`; the app default is the system proxy.
  const net = $derived<NetworkSettings_Serialize>(
    settings.network ?? { proxy_mode: 'system', proxy_url: null, no_proxy: '', pac_url: null, ca_cert_paths: [], client_certs: [] },
  );
  /** Rows added but not saved yet: a rule needs a host and a certificate. */
  let drafts = $state<HostClientCert_Serialize[]>([]);
  const rows = $derived([...net.client_certs, ...drafts]);

  type Edited = 'proxy_mode' | 'proxy_url' | 'no_proxy' | 'pac_url' | 'ca_cert_paths' | 'client_certs';

  function update(patch: Partial<Pick<NetworkSettings_Serialize, Edited>>) {
    onchange({ ...net, ...patch });
  }

  function text(e: Event): string {
    return (e.currentTarget as HTMLInputElement | HTMLTextAreaElement).value.trim();
  }

  /** Host the engine keys the proxy password by (lower case, without port or brackets). The engine
   *  reads the stored password only for a URL with a username and no inline password (`http://u@host`);
   *  any other URL has no host here, so the password field stays disabled. */
  function proxyHost(url: string | null): string | null {
    if (!url) return null;
    const rest = url.includes('://') ? url.slice(url.indexOf('://') + 3) : url;
    const authority = rest.split(/[/?#]/)[0] ?? '';
    const at = authority.lastIndexOf('@');
    if (at < 0) return null;
    const userinfo = authority.slice(0, at);
    if (!userinfo || userinfo.includes(':')) return null;
    const hostport = authority.slice(at + 1);
    const host = hostport.startsWith('[') ? hostport.slice(1).split(']')[0] : hostport.split(':')[0];
    return host ? host.toLowerCase() : null;
  }

  /** Stores a secret typed into `e`'s field and clears the field; the value never reaches settings. */
  async function storeSecret(e: Event, scope: SecretScope, key: string) {
    const input = e.currentTarget as HTMLInputElement;
    const value = input.value;
    input.value = '';
    if (!value) return;
    try {
      await ipc.call('secret_set', { scope, key, value });
      toasts.info('settings-network-secret-saved');
    } catch (err) {
      toasts.error(errorInfo(err));
    }
  }

  async function addCa() {
    const path = await open({ multiple: false, directory: false, title: t('settings-network-ca-pick') });
    if (typeof path === 'string' && !net.ca_cert_paths.includes(path)) update({ ca_cert_paths: [...net.ca_cert_paths, path] });
  }

  function editCert(index: number, part: 'host' | 'cert_path' | 'key_path', value: string) {
    const row: HostClientCert_Serialize = { ...rows[index], [part]: value };
    if (!row.key_path) delete row.key_path;
    const saved = net.client_certs.length;
    if (index < saved) {
      update({ client_certs: net.client_certs.map((c, i) => (i === index ? row : c)) });
    } else if (row.host && row.cert_path) {
      drafts = drafts.filter((_, i) => i !== index - saved);
      update({ client_certs: [...net.client_certs, row] });
    } else {
      drafts = drafts.map((d, i) => (i === index - saved ? row : d));
    }
  }

  function removeCert(index: number) {
    const saved = net.client_certs.length;
    if (index < saved) update({ client_certs: net.client_certs.filter((_, i) => i !== index) });
    else drafts = drafts.filter((_, i) => i !== index - saved);
  }
</script>

<section data-testid="settings-network">
  <h3>{t('settings-section-network')}</h3>

  <fieldset class="field">
    <legend>{t('settings-network-proxy-mode')}</legend>
    <div class="modes">
      {#each MODES as mode (mode)}
        <label class="check">
          <input
            type="radio"
            name="network-proxy-mode"
            data-testid="network-proxy-mode"
            value={mode}
            checked={net.proxy_mode === mode}
            onchange={() => update({ proxy_mode: mode })}
          />
          <span>{t(`settings-network-mode-${mode}`)}</span>
        </label>
      {/each}
    </div>
  </fieldset>

  <label class="field">
    <span>{t('settings-network-proxy-url')}</span>
    <input
      data-testid="network-proxy-url"
      type="text"
      class="mono"
      spellcheck="false"
      placeholder={t('settings-network-proxy-url-placeholder')}
      disabled={net.proxy_mode !== 'manual'}
      value={net.proxy_url ?? ''}
      onchange={(e) => update({ proxy_url: text(e) || null })}
    />
  </label>

  <label class="field">
    <span>{t('settings-network-proxy-password')}</span>
    <input
      data-testid="network-proxy-password"
      type="password"
      autocomplete="off"
      placeholder={t('settings-network-secret-placeholder')}
      disabled={net.proxy_mode !== 'manual' || !proxyHost(net.proxy_url)}
      onchange={(e) => {
        const host = proxyHost(net.proxy_url);
        if (host) storeSecret(e, { type: 'proxy', host }, 'password');
      }}
    />
    <small>{t('settings-network-proxy-password-hint')}</small>
  </label>

  <label class="field">
    <span>{t('settings-network-no-proxy')}</span>
    <textarea
      data-testid="network-no-proxy"
      class="mono"
      rows="2"
      spellcheck="false"
      placeholder={t('settings-network-no-proxy-placeholder')}
      value={net.no_proxy}
      onchange={(e) => update({ no_proxy: text(e) })}
    ></textarea>
    <small>{t('settings-network-no-proxy-hint')}</small>
  </label>

  <label class="field">
    <span>{t('settings-network-pac-url')}</span>
    <input
      data-testid="network-pac-url"
      type="text"
      class="mono"
      spellcheck="false"
      placeholder={t('settings-network-pac-url-placeholder')}
      disabled={net.proxy_mode !== 'pac'}
      value={net.pac_url ?? ''}
      onchange={(e) => update({ pac_url: text(e) || null })}
    />
  </label>

  <div class="field">
    <span>{t('settings-network-ca')}</span>
    {#if net.ca_cert_paths.length === 0}
      <small>{t('settings-network-ca-none')}</small>
    {/if}
    {#each net.ca_cert_paths as path (path)}
      <span class="unit">
        <span class="mono path" title={path}>{path}</span>
        <button
          type="button"
          data-testid="network-ca-remove"
          onclick={() => update({ ca_cert_paths: net.ca_cert_paths.filter((p) => p !== path) })}
        >
          {t('settings-network-remove')}
        </button>
      </span>
    {/each}
    <span>
      <button type="button" data-testid="network-ca-add" onclick={addCa}>{t('settings-network-ca-add')}</button>
    </span>
    <small>{t('settings-network-ca-hint')}</small>
  </div>

  <div class="field">
    <span>{t('settings-network-certs')}</span>
    {#each rows as row, i (i)}
      <div class="cert" data-testid="network-cert-row">
        <input
          data-testid="network-cert-host"
          type="text"
          class="mono"
          spellcheck="false"
          aria-label={t('settings-network-cert-host')}
          placeholder={t('settings-network-cert-host')}
          value={row.host}
          onchange={(e) => editCert(i, 'host', text(e))}
        />
        <input
          type="text"
          class="mono"
          spellcheck="false"
          aria-label={t('settings-network-cert-path')}
          placeholder={t('settings-network-cert-path')}
          value={row.cert_path}
          onchange={(e) => editCert(i, 'cert_path', text(e))}
        />
        <input
          type="text"
          class="mono"
          spellcheck="false"
          aria-label={t('settings-network-cert-key')}
          placeholder={t('settings-network-cert-key')}
          value={row.key_path ?? ''}
          onchange={(e) => editCert(i, 'key_path', text(e))}
        />
        <input
          data-testid="network-cert-passphrase"
          type="password"
          autocomplete="off"
          aria-label={t('settings-network-cert-passphrase')}
          placeholder={t('settings-network-cert-passphrase')}
          disabled={!row.host}
          onchange={(e) => storeSecret(e, { type: 'client_cert', host: row.host }, 'passphrase')}
        />
        <button type="button" data-testid="network-cert-remove" onclick={() => removeCert(i)}>
          {t('settings-network-remove')}
        </button>
      </div>
    {/each}
    <span>
      <button type="button" data-testid="network-cert-add" onclick={() => (drafts = [...drafts, { host: '', cert_path: '' }])}>
        {t('settings-network-cert-add')}
      </button>
    </span>
    <small>{t('settings-network-certs-hint')}</small>
  </div>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }
  h3 {
    margin: 0;
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
    color: var(--color-text-muted);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    border: 0;
    min-inline-size: 0;
  }
  .field > span:first-child,
  legend {
    padding: 0;
    font-weight: var(--font-weight-medium);
  }
  legend {
    margin-block-end: var(--space-2);
  }
  small {
    color: var(--color-text-muted);
    font-size: var(--font-size-small);
  }
  .modes {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-5);
  }
  .check {
    display: inline-flex;
    gap: var(--space-4);
    align-items: center;
  }
  .unit {
    display: flex;
    gap: var(--space-4);
    align-items: center;
  }
  .path {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cert {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr)) auto;
    gap: var(--space-2);
    align-items: center;
  }
  textarea {
    resize: vertical;
  }
  .mono {
    font-family: var(--editor-font);
  }
</style>
