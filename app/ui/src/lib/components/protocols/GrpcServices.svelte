<script lang="ts">
  // The Services aside of a gRPC request: each service folds open on its methods, a method row reads its
  // kind tag and name and picks the request's method. Before any services are loaded it offers Load
  // services; once loaded, Refetch asks the server again. `head` comes first (the .proto files).
  import type { Snippet } from 'svelte';
  import type { GrpcServices } from '../../bindings';
  import { t } from '../../i18n';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';

  interface Props {
    services: GrpcServices | null;
    /** The request's method, `pkg.Service/Method`. */
    method: string;
    loading: boolean;
    /** Why the last load failed, translated; empty when it did not. */
    error: string;
    onload: (refresh: boolean) => void;
    onpick: (path: string) => void;
    head?: Snippet;
  }

  let { services, method, loading, error, onload, onpick, head }: Props = $props();

  /** Services folded open or shut by hand; the others are open when they hold the request's method. */
  let folded = $state<Record<string, boolean>>({});
  const isOpen = (name: string, paths: string[]) => folded[name] ?? paths.includes(method);
</script>

<aside class="services" data-testid="grpc-services" aria-label={t('grpc-services')}>
  <header class="bar">
    <h3>{t('grpc-services')}</h3>
    {#if services}
      <Button variant="plain" size="sm" disabled={loading} onclick={() => onload(true)}>{t('grpc-services-refetch')}</Button>
    {/if}
  </header>
  {#if head}{@render head()}{/if}
  {#if services}
    <ul class="tree">
      {#each services.services as service (service.name)}
        {@const open = isOpen(
          service.name,
          service.methods.map((m) => m.path),
        )}
        <li data-testid="grpc-service">
          <button type="button" class="service" aria-expanded={open} onclick={() => (folded[service.name] = !open)}>
            <Icon name={open ? 'chevron-down' : 'chevron-right'} size={10} />
            <span class="name">{service.name}</span>
          </button>
          {#if open}
            <ul>
              {#each service.methods as m (m.path)}
                <li>
                  <button
                    type="button"
                    class="method"
                    data-testid="grpc-method-row"
                    aria-current={m.path === method ? 'true' : undefined}
                    title={m.path}
                    onclick={() => onpick(m.path)}
                  >
                    <span class="kind">{t(`grpc-kind-${m.kind}`)}</span>
                    <span class="name">{m.name}</span>
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <div class="load">
      <Button testid="grpc-services-load" disabled={loading} onclick={() => onload(false)}>{t('grpc-services-load')}</Button>
    </div>
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</aside>

<style>
  .services {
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
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tree {
    padding: calc(var(--s1) * 1.5) var(--s2);
  }
  .service,
  .method {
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
    gap: var(--s2);
    color: var(--fg-2);
    font-weight: var(--fw-semibold);
  }
  .service .name {
    color: var(--fg);
  }
  .method {
    padding-inline-start: calc(var(--s2) + var(--indent-tree));
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kind {
    flex: none;
    padding: 0 calc(var(--s1) * 1.25);
    border-radius: var(--r-xs);
    background: var(--badge-bg);
    color: var(--badge-fg);
    font-size: var(--fs-micro);
    font-weight: var(--fw-semibold);
    line-height: var(--lh-tag);
  }
  /* The selected method: the selection tint, its text and tag in the selected colour, and the mark. */
  .method[aria-current='true'] {
    background: var(--sel-bg);
    box-shadow: var(--sh-sel-mark);
    color: var(--sel-fg);
  }
  .method[aria-current='true'] .kind {
    background: transparent;
    color: var(--sel-fg);
  }
  .load {
    display: flex;
    padding: var(--s3);
  }
  .error {
    margin: 0;
    padding: var(--s1) var(--s3);
    color: var(--err);
    font-size: var(--fs-small);
    overflow-wrap: anywhere;
  }
</style>
