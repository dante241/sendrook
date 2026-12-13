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
  import { untrack } from 'svelte';
  import type { ErrorInfo, Id } from '../../bindings';
  import { currentLang, t } from '../../i18n';
  import { loadSchema, schemas } from '../../stores/graphql-schema';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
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

  // A field shown from the query editor opens its parent type with the field marked; when the docs
  // already show that type, the way browsed to it stays.
  $effect(() => {
    if (!focus) return;
    const { type, field } = focus;
    if (untrack(() => current?.name) !== type) trail = [{ type }];
    marked = field ?? null;
    search = '';
  });

  const refText = (ref: TypeRef | null | undefined): string =>
    !ref ? '' : ref.kind === 'NON_NULL' ? `${refText(ref.ofType)}!` : ref.kind === 'LIST' ? `[${refText(ref.ofType)}]` : (ref.name ?? '');
  const named = (ref: TypeRef | null | undefined): string => (!ref ? '' : (ref.name ?? named(ref.ofType)));
  const fieldsOf = (ty: FullType): Field[] => ty.fields ?? ty.inputFields ?? ty.enumValues ?? [];
  /** Whether the field's type has fields of its own, so its name leads on to it. */
  const leadsOn = (f: Field): boolean => {
    const kind = types.get(named(f.type))?.kind;
    return kind === 'OBJECT' || kind === 'INTERFACE' || kind === 'UNION' || kind === 'INPUT_OBJECT';
  };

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
    <div class="docs-bar">
      <Button testid="graphql-docs-refetch" size="sm" disabled={busy} onclick={() => void load(true)}>{t('graphql-docs-refetch')}</Button>
      <span class="caption" data-testid="graphql-docs-caption">
        {t('graphql-docs-caption', { time: timeFormat.format(info.fetched_unix_ms), types: info.type_count })}
      </span>
    </div>
    <div class="bar find">
      <span class="query"><SearchField bind:value={search} placeholderKey="graphql-docs-search" testid="graphql-docs-search" icon={false} /></span>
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
              class="crumb"
              data-testid="graphql-docs-crumb"
              aria-current={i === trail.length - 1 ? 'page' : undefined}
              onclick={() => back(i)}>{'type' in step ? step.type : step.field}</button
            >
          {/each}
        </nav>
        <h3 class="type-name">{current.name}</h3>
        {#if current.description}<MarkdownView source={current.description} />{/if}
        {@render fields(current, trail)}
      {/if}
      <p class="source">{t('graphql-docs-source', { types: info.type_count })}</p>
    </div>
  {/if}
</section>

{#snippet fields(ty: FullType, from: Step[])}
  <Card>
    <ul class="list">
      {#each fieldsOf(ty) as f (f.name)}
        <li class="field" data-testid="graphql-docs-field" aria-current={current?.name === ty.name && marked === f.name ? 'true' : undefined}>
          <div class="line mono">
            <span class="named">
              {#if f.type && leadsOn(f)}
                <Button variant="link" onclick={() => openField(ty.name, f, from)}><span class="mono ref name">{f.name}</span></Button>
              {:else}
                <span class="name">{f.name}</span>
              {/if}
              {#if f.args?.length}
                <span class="args">({f.args.map((a) => `${a.name}: ${refText(a.type)}`).join(', ')})</span>
              {/if}
            </span>
            {#if f.type}
              <span class="type"
                ><Button variant="link" onclick={() => openType(named(f.type), from)}><span class="mono ref">{refText(f.type)}</span></Button></span
              >
            {/if}
          </div>
          {#if f.description}<div class="desc"><MarkdownView source={f.description} /></div>{/if}
        </li>
      {/each}
    </ul>
  </Card>
{/snippet}

<style>
  .docs {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
    min-inline-size: 0;
  }
  /* The bar and the search keep their height; only the body scrolls. Not the kit's fixed-height `.bar`:
     the caption wraps under Refetch Schema in the narrow aside. */
  .docs-bar {
    display: flex;
    flex: none;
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
  /* A grid cell stretches the search field across the bar. */
  .find > .query {
    display: grid;
    flex: 1;
  }
  .body {
    flex: 1;
    min-block-size: 0;
    overflow-y: auto;
    padding: calc(var(--s1) * 2.5) var(--s3);
  }
  .mono {
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  .crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    /* About one space each side of a `›`, as the artboard's breadcrumb text. */
    gap: var(--s1) calc(var(--s1) * 0.75);
    font-size: var(--fs-small);
  }
  .sep {
    color: var(--fg-2);
  }
  .crumb {
    padding: 0;
    border: none;
    background: none;
    color: var(--fg-2);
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
    margin: var(--s2) 0;
    color: var(--fg);
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  /* One row per field in the card: name (and arguments) left, type right. */
  .field {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-block-size: var(--h-pane);
    padding: var(--s1) var(--s4);
  }
  /* The separator between rows stops at the row padding, as in the artboard; it takes no height. */
  .field + .field::before {
    content: '';
    position: absolute;
    inset: 0 var(--s4) auto;
    border-top: var(--hairline) solid var(--sep-soft);
  }
  .field[aria-current='true'] {
    background: var(--sel-bg);
    box-shadow: var(--sh-sel-mark);
    color: var(--sel-fg);
  }
  .line {
    display: flex;
    gap: var(--s2);
    align-items: baseline;
    justify-content: space-between;
    min-inline-size: 0;
  }
  .named {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s1);
    min-inline-size: 0;
  }
  .type {
    flex: none;
    max-inline-size: 60%;
    text-align: end;
  }
  .type .ref {
    color: var(--c-type-ref);
  }
  .name {
    color: var(--fg);
  }
  .args {
    color: var(--fg-2);
    overflow-wrap: anywhere;
  }
  /* The marked row's text is the selected text, like a selected sidebar row: the type colour and the
     secondary grey fall under 4.5:1 on the tint. */
  .field[aria-current='true'] :is(.name, .args, .ref) {
    color: var(--sel-fg);
  }
  .desc {
    margin-block-start: var(--s05);
    font-size: var(--fs-small);
  }
  .source {
    margin: var(--s2) 0 0;
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
</style>
