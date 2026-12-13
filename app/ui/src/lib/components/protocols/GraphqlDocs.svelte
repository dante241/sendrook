<script lang="ts" module>
  /** A field the docs should open on: its parent type, the field marked as current. */
  export interface DocsFocus {
    type: string;
    field?: string;
  }
</script>

<script lang="ts">
  // The docs explorer of a GraphQL request: nothing is fetched until Load Schema; then the caption (when
  // and how many types), search over types and fields, the root operation types, a type's fields where a
  // field name opens its type and the type opens itself, a breadcrumb back, and Markdown descriptions.
  // Reads the introspection result the engine returned (`schemas`); never asks on its own.
  import type { ErrorInfo, Id } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { loadSchema, schemas } from '../../stores/graphql-schema';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import MarkdownView from '../docs/MarkdownView.svelte';

  let { id, focus = null }: { id: Id; focus?: DocsFocus | null } = $props();

  interface TypeRef {
    kind: string;
    name: string | null;
    ofType: TypeRef | null;
  }
  interface Field {
    name: string;
    description?: string | null;
    args?: { name: string; type: TypeRef }[];
    type?: TypeRef;
  }
  interface FullType {
    kind: string;
    name: string;
    description?: string | null;
    fields?: Field[] | null;
    inputFields?: Field[] | null;
    enumValues?: Field[] | null;
  }
  interface Introspection {
    queryType: { name: string } | null;
    mutationType: { name: string } | null;
    subscriptionType: { name: string } | null;
    types: FullType[];
  }
  /** One step of the way to the type shown: a type, or the field that led to the next type. */
  type Step = { type: string } | { field: string };

  let busy = $state(false);
  let search = $state('');
  let trail = $state<Step[]>([]);
  let marked = $state<string | null>(null);

  const info = $derived.by(() => {
    const entry = $schemas[id];
    return entry && 'info' in entry ? entry.info : null;
  });
  const schema = $derived<Introspection | null>(info ? JSON.parse(info.schema_json) : null);
  const types = $derived(new Map((schema?.types ?? []).map((ty) => [ty.name, ty])));
  const roots = $derived(
    [schema?.queryType, schema?.mutationType, schema?.subscriptionType].flatMap((r) => (r && types.has(r.name) ? [types.get(r.name)!] : [])),
  );
  const timeFormat = $derived(new Intl.DateTimeFormat(currentLang(), { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }));

  /** The type on screen: the last type of the trail (none: the root). */
  const current = $derived.by(() => {
    for (let i = trail.length - 1; i >= 0; i--) {
      const step = trail[i];
      if ('type' in step) return types.get(step.type) ?? null;
    }
    return null;
  });

  // A field shown from the query editor opens its parent type with the field marked.
  $effect(() => {
    if (!focus) return;
    trail = [{ type: focus.type }];
    marked = focus.field ?? null;
    search = '';
  });

  const refText = (ref: TypeRef | null | undefined): string =>
    !ref ? '' : ref.kind === 'NON_NULL' ? `${refText(ref.ofType)}!` : ref.kind === 'LIST' ? `[${refText(ref.ofType)}]` : (ref.name ?? '');
  const named = (ref: TypeRef | null | undefined): string => (!ref ? '' : (ref.name ?? named(ref.ofType)));
  const fieldsOf = (ty: FullType): Field[] => ty.fields ?? ty.inputFields ?? ty.enumValues ?? [];

  const results = $derived.by(() => {
    const q = search.trim().toLocaleLowerCase();
    if (!q) return null;
    const found: { type: string; field?: string }[] = [];
    for (const ty of types.values()) {
      if (ty.name.startsWith('__')) continue;
      if (ty.name.toLocaleLowerCase().includes(q)) found.push({ type: ty.name });
      for (const f of fieldsOf(ty)) if (f.name.toLocaleLowerCase().includes(q)) found.push({ type: ty.name, field: f.name });
    }
    return found;
  });

  async function load(refresh: boolean) {
    busy = true;
    try {
      await loadSchema(id, refresh);
    } catch (e) {
      // `loadSchema` throws the engine's error as it keeps it.
      notify.error(e as ErrorInfo);
    } finally {
      busy = false;
    }
  }

  function openType(name: string, from: Step[] = trail) {
    trail = [...from, { type: name }];
    marked = null;
  }

  function openField(parent: string, field: Field, from: Step[] = trail) {
    const base = from.length ? from : [{ type: parent }];
    trail = [...base, { field: field.name }, { type: named(field.type) }];
    marked = null;
  }

  /** A crumb goes back to its place; the first one (a root type) goes back to the root. */
  function back(i: number) {
    marked = null;
    if (i === 0) trail = [];
    else trail = trail.slice(0, 'field' in trail[i] ? i + 2 : i + 1);
  }

  function pick(r: { type: string; field?: string }) {
    search = '';
    trail = [{ type: r.type }];
    marked = r.field ?? null;
  }
</script>

<section class="docs" data-testid="graphql-docs" aria-label={t('graphql-tab-docs')}>
  {#if !info}
    <Empty>
      {t('graphql-docs-empty')}
      {#snippet action()}
        <Button testid="graphql-docs-load" disabled={busy} onclick={() => void load(false)}>{t('graphql-docs-load')}</Button>
      {/snippet}
    </Empty>
  {:else}
    <div class="bar">
      <Button testid="graphql-docs-refetch" size="sm" disabled={busy} onclick={() => void load(true)}>{t('graphql-docs-refetch')}</Button>
      <span class="caption" data-testid="graphql-docs-caption">
        {t('graphql-docs-caption', { time: timeFormat.format(info.fetched_unix_ms), types: info.type_count })}
      </span>
    </div>
    <div class="find">
      <SearchField bind:value={search} placeholderKey="graphql-docs-search" testid="graphql-docs-search" size="sm" />
    </div>
    <div class="body">
      {#if results}
        {#if results.length === 0}
          <Empty>{t('graphql-docs-no-results')}</Empty>
        {:else}
          <ul class="list">
            {#each results as r (`${r.type}.${r.field ?? ''}`)}
              <li>
                <Button variant="link" onclick={() => pick(r)}
                  ><span class="mono ref">{r.field ? `${r.type}.${r.field}` : r.type}</span></Button
                >
              </li>
            {/each}
          </ul>
        {/if}
      {:else if !current}
        {#each roots as root (root.name)}
          <h3 class="mono type-name">{root.name}</h3>
          {@render fields(root, [{ type: root.name }])}
        {/each}
      {:else}
        <nav class="crumbs" aria-label={t('graphql-tab-docs')}>
          {#each trail as step, i (i)}
            {#if i > 0}<span class="sep" aria-hidden="true">›</span>{/if}
            <button
              type="button"
              class="crumb mono"
              data-testid="graphql-docs-crumb"
              aria-current={i === trail.length - 1 ? 'page' : undefined}
              onclick={() => back(i)}>{'type' in step ? step.type : step.field}</button
            >
          {/each}
        </nav>
        <h3 class="mono type-name">{current.name}</h3>
        {#if current.description}<MarkdownView source={current.description} />{/if}
        {@render fields(current, trail)}
      {/if}
    </div>
    <p class="foot">{t('graphql-docs-source', { types: info.type_count })}</p>
  {/if}
</section>

{#snippet fields(ty: FullType, from: Step[])}
  <ul class="list">
    {#each fieldsOf(ty) as f (f.name)}
      <li class="field" data-testid="graphql-docs-field" aria-current={current?.name === ty.name && marked === f.name ? 'true' : undefined}>
        <div class="line mono">
          {#if f.type}
            <Button variant="link" onclick={() => openField(ty.name, f, from)}><span class="mono ref name">{f.name}</span></Button>
          {:else}
            <span class="name">{f.name}</span>
          {/if}
          {#if f.args?.length}
            <span class="args">({f.args.map((a) => `${a.name}: ${refText(a.type)}`).join(', ')})</span>
          {/if}
          {#if f.type}
            <Button variant="link" onclick={() => openType(named(f.type), from)}><span class="mono ref">{refText(f.type)}</span></Button>
          {/if}
        </div>
        {#if f.description}<div class="desc"><MarkdownView source={f.description} /></div>{/if}
      </li>
    {/each}
  </ul>
{/snippet}

<style>
  .docs {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
    min-inline-size: 0;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2);
    padding: var(--s2) var(--s3);
    border-bottom: var(--hairline) solid var(--sep);
  }
  .caption {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .find {
    padding: var(--s2) var(--s3) 0;
  }
  .body {
    flex: 1;
    min-block-size: 0;
    overflow-y: auto;
    padding: var(--s2) var(--s3);
  }
  .mono {
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  .crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s1);
    margin-block-end: var(--s2);
  }
  .sep {
    color: var(--fg-3);
  }
  .crumb {
    padding: 0;
    border: none;
    background: none;
    color: var(--link);
    font: inherit;
    overflow-wrap: anywhere;
    text-align: start;
  }
  /* A type or field reference: wraps anywhere instead of the link button's single line. */
  .ref {
    white-space: normal;
    overflow-wrap: anywhere;
    text-align: start;
  }
  .crumb[aria-current='page'] {
    color: var(--fg);
  }
  .type-name {
    margin: var(--s2) 0 var(--s1);
    color: var(--fg);
    font-weight: var(--fw-semibold);
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .field {
    padding: var(--s1) var(--s2);
    border-radius: var(--r-sm);
  }
  .field[aria-current='true'] {
    background: var(--sel-bg);
    box-shadow: var(--sh-sel-mark);
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s1);
    min-inline-size: 0;
  }
  .name {
    color: var(--fg);
  }
  .args {
    color: var(--fg-2);
    overflow-wrap: anywhere;
  }
  .desc {
    margin-block-start: var(--s05);
    font-size: var(--fs-small);
  }
  .foot {
    flex: none;
    margin: 0;
    padding: var(--s2) var(--s3);
    border-top: var(--hairline) solid var(--sep);
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
</style>
