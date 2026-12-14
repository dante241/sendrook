<script lang="ts" module>
  export interface SoapPick {
    service: string;
    port: string;
    operation: string;
  }
</script>

<script lang="ts">
  // The Operations aside of a SOAP request: the WSDL (URL or workspace file) with Load, then the WSDL's
  // services, each folding open on its ports (a chip reads the SOAP version), each port on its operations;
  // an operation row picks it. Once loaded, Refetch asks again and the search keeps the matching operations.
  import type { SoapServices } from '../../bindings';
  import { t } from '../../i18n';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import TextField from '../../ui/TextField.svelte';

  interface Props {
    services: SoapServices | null;
    /** The WSDL as typed; Load commits it. */
    wsdl: string;
    /** The request's operation; empty fields when none is chosen. */
    selected: SoapPick;
    loading: boolean;
    /** Why the last load or pick failed, translated; empty when it did not. */
    error: string;
    onload: (refresh: boolean) => void;
    onpick: (pick: SoapPick) => void;
  }

  let { services, wsdl = $bindable(), selected, loading, error, onload, onpick }: Props = $props();

  let query = $state('');
  /** Services and ports folded open or shut by hand; the others follow the selection and the search. */
  let folded = $state<Record<string, boolean>>({});
  const needle = $derived(query.trim().toLowerCase());

  /** The services with only their ports holding a matching operation, and those operations. */
  const shown = $derived(
    (services?.services ?? [])
      .map((s) => ({
        ...s,
        ports: s.ports
          .map((p) => ({ ...p, operations: p.operations.filter((o) => o.name.toLowerCase().includes(needle)) }))
          .filter((p) => !needle || p.operations.length > 0),
      }))
      .filter((s) => !needle || s.ports.length > 0),
  );

  const serviceOpen = (service: string) => folded[service] ?? true;
  const portOpen = (service: string, port: string) =>
    folded[`${service}/${port}`] ??
    (needle !== '' || !selected.operation || (selected.service === service && selected.port === port));
</script>

<aside class="operations" data-testid="soap-operations" aria-label={t('soap-operations')}>
  <header class="bar">
    <h3>{t('soap-operations')}</h3>
    {#if services}
      <Button testid="soap-refetch" variant="plain" size="sm" disabled={loading} onclick={() => onload(true)}>{t('soap-refetch')}</Button>
    {/if}
  </header>
  <div class="wsdl">
    <TextField
      testid="soap-wsdl"
      mono
      spellcheck="false"
      autocomplete="off"
      aria-label={t('soap-wsdl')}
      placeholder={t('soap-wsdl-placeholder')}
      title={wsdl}
      bind:value={wsdl}
      onkeydown={(e) => {
        if (e.key === 'Enter' && !loading) onload(false);
      }}
    />
    <Button testid="soap-wsdl-load" size="sm" disabled={loading} onclick={() => onload(false)}>{t('soap-wsdl-load')}</Button>
  </div>
  {#if services}
    <div class="find">
      <SearchField testid="soap-search" size="sm" placeholderKey="soap-search" bind:value={query} />
    </div>
    <ul class="tree">
      {#each shown as service (service.name)}
        {@const open = serviceOpen(service.name)}
        <li>
          <button
            type="button"
            class="row service"
            data-testid="soap-service"
            aria-expanded={open}
            title={service.name}
            onclick={() => (folded[service.name] = !open)}
          >
            <Icon name={open ? 'chevron-down' : 'chevron-right'} size={10} />
            <span class="name">{service.name}</span>
          </button>
          {#if open}
            <ul>
              {#each service.ports as port (port.name)}
                {@const key = `${service.name}/${port.name}`}
                {@const portIsOpen = portOpen(service.name, port.name)}
                <li>
                  <button
                    type="button"
                    class="row port"
                    data-testid="soap-port"
                    aria-expanded={portIsOpen}
                    title={port.name}
                    onclick={() => (folded[key] = !portIsOpen)}
                  >
                    <Icon name={portIsOpen ? 'chevron-down' : 'chevron-right'} size={10} />
                    <span class="name">{port.name}</span>
                    <span class="version" data-testid="soap-port-version">
                      {t(port.version === 'soap12' ? 'soap-version-12' : 'soap-version-11')}
                    </span>
                  </button>
                  {#if portIsOpen}
                    <ul>
                      {#each port.operations as op (op.name)}
                        <li>
                          <button
                            type="button"
                            class="row operation"
                            data-testid="soap-operation"
                            aria-current={selected.service === service.name &&
                            selected.port === port.name &&
                            selected.operation === op.name
                              ? 'true'
                              : undefined}
                            title={op.name}
                            onclick={() => onpick({ service: service.name, port: port.name, operation: op.name })}
                          >
                            <span class="name">{op.name}</span>
                          </button>
                        </li>
                      {/each}
                    </ul>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="none">{t('soap-operations-empty')}</p>
  {/if}
  {#if error}<p class="error" data-testid="soap-error" role="alert">{error}</p>{/if}
</aside>

<style>
  .operations {
    display: flex;
    flex-direction: column;
    min-block-size: 0;
    overflow-y: auto;
    background: var(--bg-2);
  }
  .bar {
    justify-content: space-between;
  }
  h3 {
    margin: 0;
    font-size: var(--fs-note);
    font-weight: var(--fw-bold);
  }
  .wsdl {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    padding: var(--s2) var(--s3);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .wsdl > :global([data-testid='soap-wsdl-load']) {
    align-self: flex-start;
  }
  .find {
    display: flex;
    flex-direction: column;
    padding: var(--s2) var(--s3) 0;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tree {
    padding: calc(var(--s1) * 1.5) var(--s2);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--s2);
    inline-size: 100%;
    min-inline-size: 0;
    block-size: calc(var(--s1) * 7.5);
    padding-inline: calc(var(--s1) * 2.5);
    border: 0;
    border-radius: var(--r-row);
    background: none;
    color: var(--fg);
    font: inherit;
    text-align: start;
  }
  .service {
    color: var(--fg-2);
    font-weight: var(--fw-semibold);
  }
  .service .name {
    color: var(--fg);
  }
  .port {
    padding-inline-start: calc(calc(var(--s1) * 2.5) + var(--indent-tree));
  }
  .operation {
    padding-inline-start: calc(var(--s2) + var(--indent-tree) * 2);
  }
  .name {
    flex: 0 1 auto;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .version {
    flex: none;
    margin-inline-start: auto;
    padding: 0 calc(var(--s1) * 1.25);
    border-radius: var(--r-xs);
    background: var(--badge-bg);
    color: var(--badge-fg);
    font-size: var(--fs-micro);
    font-weight: var(--fw-semibold);
    line-height: var(--lh-tag);
  }
  /* The chosen operation: the selection tint, its text in the selected colour, and the mark. */
  .operation[aria-current='true'] {
    background: var(--sel-bg);
    box-shadow: var(--sh-sel-mark);
    color: var(--sel-fg);
  }
  .none {
    margin: 0;
    padding: var(--s3);
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .error {
    margin: 0;
    padding: var(--s1) var(--s3);
    color: var(--err);
    font-size: var(--fs-small);
    overflow-wrap: anywhere;
  }
</style>
