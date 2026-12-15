<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { get } from 'svelte/store';
  import type { Variable_Deserialize, Variable_Serialize } from '../../bindings';
  import { executeCommand } from '../../commands';
  import { t } from '../../i18n';
  import { env } from '../../stores/env';
  import { view } from '../../stores/view';
  import Button from '../../ui/Button.svelte';
  import SearchField from '../../ui/SearchField.svelte';
  import Tag from '../../ui/Tag.svelte';
  import TextField from '../../ui/TextField.svelte';
  import TemplateSuggest from '../template/TemplateSuggest.svelte';
  import { envContext } from './env-context';
  import { envScope } from './env-view';

  // The variables in reach at a glance, over the status bar: the active environment's rows, then the
  // globals. A plain value is edited in place (Enter or leaving the field saves it, one write; Escape
  // puts it back) with the `{{` suggestions; a secret row only says it is secret, its value never comes
  // here. Escape or a press outside closes it (`onclose(true)` gives the focus back to the opener).
  let { anchor, onclose }: { anchor: HTMLElement | undefined; onclose: (refocus: boolean) => void } = $props();

  /** Past this many rows the filter field shows. */
  const FILTER_FROM = 8;

  const snapshot = env.snapshot;
  const active = $derived($snapshot?.environments.find((e) => e.id === $snapshot?.active) ?? null);
  const color = $derived(active?.color ?? 'gray');
  const own = $derived((active?.variables ?? []) as Variable_Serialize[]);
  const globals = $derived(($snapshot?.globals ?? []) as Variable_Serialize[]);
  const context = $derived(envContext($snapshot, active?.id ?? null));

  let query = $state('');
  const q = $derived(query.trim().toLowerCase());
  const filtering = $derived(own.length + globals.length > FILTER_FROM);
  const matches = (v: Variable_Serialize) =>
    !q || v.key.toLowerCase().includes(q) || (!v.secret && v.value.toLowerCase().includes(q));
  const rowsOf = (list: Variable_Serialize[]) => list.map((v, index) => ({ v, index })).filter(({ v }) => !filtering || matches(v));
  const sections = $derived([
    ...(active ? [{ scope: 'env' as const, label: null, rows: rowsOf(own) }] : []),
    { scope: 'globals' as const, label: t('env-globals'), rows: rowsOf(globals) },
  ]);

  /** Text typed and not yet saved, per `scope␀key`. */
  let drafts = $state<Record<string, string>>({});
  /** Value being saved per row, so Enter then leaving the field writes once. */
  const sending: Record<string, string> = {};
  let field = $state<HTMLInputElement>();
  let panel = $state<HTMLElement>();
  let root = $state<HTMLElement>();

  const rowKey = (scope: string, key: string) => `${scope}\u0000${key}`;

  async function commit(scope: 'env' | 'globals', index: number) {
    const list = scope === 'env' ? own : globals;
    const v = list[index];
    if (!v) return;
    const k = rowKey(scope, v.key);
    const draft = drafts[k];
    if (draft === undefined || sending[k] === draft) return;
    if (draft === v.value) {
      delete drafts[k];
      return;
    }
    sending[k] = draft;
    const rows = list.map((x, i) => (i === index ? { ...x, value: draft } : x)) as Variable_Deserialize[];
    try {
      if (scope === 'env' && active) await env.save({ ...active, variables: rows });
      else await env.setGlobals(rows);
    } finally {
      delete sending[k];
      if (drafts[k] === draft) delete drafts[k];
    }
  }

  function onfieldkey(e: KeyboardEvent, scope: 'env' | 'globals', index: number, key: string) {
    if (e.defaultPrevented) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      void commit(scope, index);
    } else if (e.key === 'Escape' && drafts[rowKey(scope, key)] !== undefined) {
      // A change in the field goes back first; the next Escape closes.
      e.preventDefault();
      delete drafts[rowKey(scope, key)];
    }
  }

  function manage() {
    onclose(false);
    if (active) envScope.set({ kind: 'env', id: active.id });
    else envScope.set({ kind: 'globals' });
    if (get(view) !== 'environments') void executeCommand('toggle-environments');
  }

  onMount(() => {
    void tick().then(() => (panel?.querySelector<HTMLInputElement>('[data-testid="env-peek-filter"]') ?? panel)?.focus());
  });

  // A press outside the panel and its opener closes it, leaving the focus where the press put it.
  $effect(() => {
    const outside = (e: PointerEvent) => {
      const target = e.target as Node;
      if (!root?.contains(target) && !anchor?.contains(target)) onclose(false);
    };
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  });
</script>

<div class="peek" bind:this={root}>
  <div
    class="menu static"
    role="dialog"
    aria-label={t('env-peek-title')}
    data-testid="env-peek"
    tabindex="-1"
    bind:this={panel}
    onkeydown={(e) => {
      if (e.key === 'Escape' && !e.defaultPrevented) {
        e.preventDefault();
        onclose(true);
      }
    }}
  >
    <div class="peek-head" data-testid="env-peek-name" title={active?.name ?? t('status-env-none')}>
      <span class={['dotc', `env-${color}`]} aria-hidden="true"></span>
      <span class="peek-name">{active?.name ?? t('status-env-none')}</span>
    </div>
    {#if filtering}
      <div class="peek-filter">
        <SearchField bind:value={query} placeholderKey="env-peek-filter" testid="env-peek-filter" size="sm" autocomplete="off" spellcheck={false} />
      </div>
    {/if}
    <div class="peek-list">
      {#each sections as section (section.scope)}
        <section class="peek-sec" data-testid="env-peek-{section.scope}" aria-label={section.label ?? active?.name}>
          {#if section.label}<h3 class="peek-sub">{section.label}</h3>{/if}
          {#each section.rows as { v, index } (v.key)}
            {@const k = rowKey(section.scope, v.key)}
            <div class={['peek-var', v.enabled === false && 'off']} data-testid="env-peek-row" data-key={v.key}>
              <span class="peek-key" title={v.key}>{v.key}</span>
              {#if v.secret}
                <span class="peek-secret" data-testid="env-peek-secret"><Tag>{t('env-peek-secret')}</Tag></span>
              {:else}
                <span class="peek-val">
                  <TextField
                    mono
                    testid="env-peek-value"
                    aria-label={t('env-peek-value-label', { name: v.key })}
                    autocomplete="off"
                    spellcheck="false"
                    bind:value={() => drafts[k] ?? v.value, (next) => (drafts[k] = next)}
                    onfocus={(e) => (field = e.currentTarget)}
                    onkeydown={(e) => onfieldkey(e, section.scope, index, v.key)}
                    onblur={() => void commit(section.scope, index)}
                  />
                </span>
              {/if}
            </div>
          {:else}
            <p class="peek-none">{t('env-peek-empty')}</p>
          {/each}
        </section>
      {/each}
    </div>
    <div class="peek-foot">
      <Button variant="link" size="sm" testid="env-peek-manage" onclick={manage}>{t('env-peek-manage')}</Button>
    </div>
  </div>
  <TemplateSuggest input={field} {context} />
</div>

<style>
  /* Opens upwards from the status bar, from the opener's start edge. */
  .peek {
    position: absolute;
    inset-block-end: calc(100% + var(--s1));
    inset-inline-start: 0;
    z-index: var(--z-menu);
    inline-size: calc(var(--s1) * 90);
    max-inline-size: calc(100vw - var(--s8));
    color: var(--fg);
  }
  .peek > :global(*) {
    max-block-size: calc(100vh - var(--h-titlebar) * 2);
  }
  .peek-head {
    display: flex;
    align-items: center;
    gap: var(--s15);
    padding: var(--s1) var(--s2);
    font-weight: var(--fw-semibold);
    min-inline-size: 0;
  }
  .peek-name,
  .peek-key {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .peek-filter {
    padding: var(--s1) var(--s2);
  }
  .peek-list {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    padding-block: var(--s1);
  }
  .peek-sec {
    display: flex;
    flex-direction: column;
    gap: var(--s05);
  }
  .peek-sub {
    margin: 0;
    padding: var(--s1) var(--s2) 0;
    font-size: var(--fs-small);
    font-weight: var(--fw-semibold);
    color: var(--fg-2);
  }
  .peek-var {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
    align-items: center;
    gap: var(--s2);
    padding: 0 var(--s2);
  }
  .peek-key {
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  /* A row that is not used reads quieter, in the secondary text colour (never by opacity). */
  .peek-var.off .peek-key {
    color: var(--fg-2);
    text-decoration: line-through;
  }
  .peek-val > :global(*) {
    inline-size: 100%;
    min-inline-size: 0;
  }
  .peek-var.off .peek-val > :global(*) {
    color: var(--fg-2);
  }
  .peek-none {
    margin: 0;
    padding: 0 var(--s2);
    color: var(--fg-2);
  }
  .peek-foot {
    display: flex;
    justify-content: flex-end;
    padding: var(--s1) var(--s2) 0;
    border-block-start: var(--hairline) solid var(--sep);
  }
</style>
