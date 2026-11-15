<script lang="ts">
  import { save as saveDialog } from '@tauri-apps/plugin-dialog';
  import { onDestroy, tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import type { ResponseView_Serialize, SearchHit, TextMode } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { formatSize } from '../../i18n/format';
  import { errorInfo, ipc } from '../../ipc';
  import { comboLabel, isMac } from '../../shortcuts';
  import { settings } from '../../stores/settings';
  import { toasts } from '../../stores/toasts';
  import { flatten, parseJson, rowText } from './json-tree';
  import { Pages } from './pages.svelte';
  import VirtualLines from './VirtualLines.svelte';

  // Body of one completed response (the parent re-creates this view per response). Text is read in
  // pages through `response_text`; only bodies within the display limit are loaded whole (JSON tree,
  // copy, preview).
  let { tabId, view }: { tabId: string; view: ResponseView_Serialize } = $props();

  /** `UserSettings::display_limit_bytes` default, used until the settings are loaded. */
  const DEFAULT_LIMIT = 2 * 1024 * 1024;
  /** Largest `response_bytes` read. */
  const CHUNK = 1024 * 1024;
  const PAGE_LINES = 200;
  const HEX_WIDTH = 16;
  const HEX_PAGE = 256;
  /** Same cap as `response_search`. */
  const MAX_HITS = 10_000;
  const FIND = { code: 'KeyF', key: 'f', mod: true };

  type Mode = 'pretty' | 'raw' | 'preview' | 'hex';
  type Preview = 'html' | 'image' | 'pdf' | 'audio' | 'video';
  /** A match at `line`; `start..end` are chars in tree rows, UTF-8 bytes in engine lines. */
  type Hit = SearchHit;

  const len = $derived(view.body.len);
  const mime = $derived(view.body.mime?.split(';')[0].trim().toLowerCase() ?? '');
  const isText = $derived(view.body.is_text);
  const isJson = $derived(mime === 'application/json' || mime.endsWith('+json'));
  const preview = $derived(previewKind(mime));
  const paged = $derived(len > ($settings?.display_limit_bytes ?? DEFAULT_LIMIT));
  const modes = $derived<Mode[]>([
    ...(isText ? (['pretty', 'raw'] as const) : []),
    ...(preview ? (['preview'] as const) : []),
    'hex',
  ]);

  function previewKind(m: string): Preview | null {
    if (m === 'text/html' || m === 'application/xhtml+xml') return 'html';
    if (m === 'application/pdf') return 'pdf';
    const top = m.split('/')[0];
    return top === 'image' || top === 'audio' || top === 'video' ? top : null;
  }

  // svelte-ignore state_referenced_locally
  let mode = $state<Mode>(view.body.is_text ? 'pretty' : previewKind(mime) ? 'preview' : 'hex');
  let wrap = $state(false);
  let lines = $state<VirtualLines>();

  const textMode = $derived<TextMode>(mode === 'raw' ? 'Raw' : 'Pretty');

  function decode(base64: string): Uint8Array<ArrayBuffer> {
    return Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
  }

  const utf8 = new TextDecoder();

  // --- whole body (within the display limit, or on demand for preview/copy) ---

  let whole: Promise<Uint8Array<ArrayBuffer>> | null = null;

  function allBytes(): Promise<Uint8Array<ArrayBuffer>> {
    whole ??= (async () => {
      const out = new Uint8Array(len);
      for (let offset = 0; offset < len; offset += CHUNK) {
        const part = await ipc.call('response_bytes', { tabId, offset, len: Math.min(CHUNK, len - offset) });
        out.set(decode(part), offset);
      }
      return out;
    })();
    whole.catch(() => (whole = null));
    return whole;
  }

  // --- pages ---

  function textPages(m: TextMode) {
    return new Pages<string>(PAGE_LINES, async (start, count) => {
      const page = await ipc.call('response_text', { tabId, mode: m, start, count });
      return { items: page.lines, total: page.total_lines };
    });
  }

  const pages: Record<TextMode, Pages<string>> = { Raw: textPages('Raw'), Pretty: textPages('Pretty') };

  // svelte-ignore state_referenced_locally
  const hexRows = Math.ceil(view.body.len / HEX_WIDTH);
  const hex = new Pages<Uint8Array>(
    HEX_PAGE,
    async (start, count) => {
      const offset = start * HEX_WIDTH;
      const bytes = decode(
        await ipc.call('response_bytes', { tabId, offset, len: Math.min(count * HEX_WIDTH, len - offset) }),
      );
      const items: Uint8Array[] = [];
      for (let i = 0; i < bytes.length; i += HEX_WIDTH) items.push(bytes.subarray(i, i + HEX_WIDTH));
      return { items, total: hexRows };
    },
    hexRows,
  );

  function hexOf(bytes: Uint8Array): string {
    const cells = [...bytes].map((b) => b.toString(16).padStart(2, '0'));
    return `${cells.slice(0, 8).join(' ')}  ${cells.slice(8).join(' ')}`.padEnd(HEX_WIDTH * 3 + 1);
  }

  function asciiOf(bytes: Uint8Array): string {
    return String.fromCharCode(...[...bytes].map((b) => (b >= 0x20 && b < 0x7f ? b : 0x2e)));
  }

  // --- JSON tree (whole body, within the limit) ---

  const useTree = $derived(mode === 'pretty' && isJson && !paged);
  /** `undefined` while loading; `null` when the body is not valid JSON (engine pretty lines instead). */
  let tree = $state<{ value: unknown } | null>();
  let treeRequested = false;
  const folded = new SvelteSet<string>();
  const treeRows = $derived(tree ? flatten(tree.value, folded) : []);
  const treeShown = $derived(useTree && Boolean(tree));

  $effect(() => {
    if (!useTree || treeRequested) return;
    treeRequested = true;
    allBytes().then(
      (bytes) => (tree = parseJson(utf8.decode(bytes))),
      (e) => {
        tree = null;
        toasts.error(errorInfo(e));
      },
    );
  });

  function toggleFold(path: string) {
    if (folded.has(path)) folded.delete(path);
    else folded.add(path);
  }

  // --- search ---

  let searchOpen = $state(false);
  let pattern = $state('');
  let regex = $state(false);
  let current = $state(0);
  let engineHits = $state<Hit[]>([]);
  let engineError = $state<string | null>(null);
  let searchInput = $state<HTMLInputElement>();

  const searchable = $derived(mode === 'pretty' || mode === 'raw');
  const searching = $derived(searchOpen && searchable && pattern !== '');

  function escapeRegex(s: string): string {
    return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  }

  /** Matches over the visible tree rows (the tree is in memory, so no engine round-trip). */
  const treeSearch = $derived.by((): { hits: Hit[]; error: string | null } => {
    if (!searching || !treeShown) return { hits: [], error: null };
    let re: RegExp;
    try {
      re = new RegExp(regex ? pattern : escapeRegex(pattern), 'gi');
    } catch (e) {
      return { hits: [], error: tCode('engine.bad_regex', { reason: (e as Error).message }) };
    }
    const hits: Hit[] = [];
    for (let line = 0; line < treeRows.length && hits.length < MAX_HITS; line++) {
      for (const m of rowText(treeRows[line]).matchAll(re)) {
        if (m[0].length === 0) continue;
        hits.push({ line, start: m.index, end: m.index + m[0].length });
        if (hits.length === MAX_HITS) break;
      }
    }
    return { hits, error: null };
  });

  $effect(() => {
    if (!searching || treeShown) {
      engineHits = [];
      engineError = null;
      return;
    }
    const query = { mode: textMode, pattern, regex, case_sensitive: false };
    let stale = false;
    const timer = setTimeout(async () => {
      try {
        const hits = await ipc.call('response_search', { tabId, query });
        if (stale) return;
        engineHits = hits;
        engineError = null;
      } catch (e) {
        if (stale) return;
        const info = errorInfo(e);
        engineHits = [];
        engineError = tCode(info.code, info.detail);
      }
    }, 150);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });

  const hits = $derived(treeShown ? treeSearch.hits : engineHits);
  const searchError = $derived(treeShown ? treeSearch.error : engineError);
  const active = $derived(hits.length ? Math.min(current, hits.length - 1) : -1);
  /** Hit ranges per line, each with its index in `hits`. */
  const byLine = $derived.by(() => {
    const map = new Map<number, (Hit & { index: number })[]>();
    hits.forEach((h, index) => map.set(h.line, [...(map.get(h.line) ?? []), { ...h, index }]));
    return map;
  });

  $effect(() => {
    const hit = hits[active];
    if (hit) untrack(() => lines?.scrollTo(hit.line));
  });

  /** Char index of UTF-8 byte offset `byte` in `text`. */
  function charAt(text: string, byte: number): number {
    let bytes = 0;
    let i = 0;
    while (i < text.length && bytes < byte) {
      const cp = text.codePointAt(i) ?? 0;
      bytes += cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
      i += cp > 0xffff ? 2 : 1;
    }
    return i;
  }

  /** `text` cut into plain and matched pieces (`hit` = index in `hits`). */
  function pieces(text: string, line: number, bytes: boolean): { text: string; hit: number | null }[] {
    const ranges = byLine.get(line);
    if (!ranges) return [{ text, hit: null }];
    const out: { text: string; hit: number | null }[] = [];
    let at = 0;
    for (const r of ranges) {
      const s = bytes ? charAt(text, r.start) : r.start;
      const e = bytes ? charAt(text, r.end) : r.end;
      if (s < at) continue;
      if (s > at) out.push({ text: text.slice(at, s), hit: null });
      out.push({ text: text.slice(s, e), hit: r.index });
      at = e;
    }
    if (at < text.length) out.push({ text: text.slice(at), hit: null });
    return out;
  }

  async function openSearch() {
    if (!searchable) mode = 'pretty';
    searchOpen = true;
    await tick();
    searchInput?.focus();
    searchInput?.select();
  }

  function closeSearch() {
    searchOpen = false;
  }

  function step(by: number) {
    if (hits.length) current = (active + by + hits.length) % hits.length;
  }

  function onWindowKey(e: KeyboardEvent) {
    if (e.defaultPrevented || !isText) return;
    const mac = isMac();
    if (!(mac ? e.metaKey : e.ctrlKey) || (mac ? e.ctrlKey : e.metaKey) || e.altKey || e.shiftKey) return;
    if (e.code ? e.code !== FIND.code : e.key.toLowerCase() !== FIND.key) return;
    e.preventDefault();
    openSearch();
  }

  function onSearchKey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      step(e.shiftKey ? -1 : 1);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      closeSearch();
    }
  }

  // --- preview ---

  let previewUrl = $state<string | null>(null);
  let previewHtml = $state<string | null>(null);
  let previewRequested = false;

  $effect(() => {
    if (mode !== 'preview' || previewRequested) return;
    previewRequested = true;
    allBytes().then(
      (bytes) => {
        if (preview === 'html') previewHtml = utf8.decode(bytes);
        else previewUrl = URL.createObjectURL(new Blob([bytes], { type: mime }));
      },
      (e) => toasts.error(errorInfo(e)),
    );
  });

  onDestroy(() => {
    if (previewUrl) URL.revokeObjectURL(previewUrl);
  });

  // --- copy / save ---

  async function copy() {
    try {
      await navigator.clipboard.writeText(utf8.decode(await allBytes()));
      toasts.info('viewer-copied');
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }

  function suggestedName(): string {
    try {
      return decodeURIComponent(new URL(view.url).pathname.split('/').filter(Boolean).at(-1) ?? '') || 'response';
    } catch {
      return 'response';
    }
  }

  async function saveBody() {
    const path = await saveDialog({ defaultPath: suggestedName() });
    if (!path) return;
    try {
      const written = await ipc.call('response_save', { tabId, path });
      toasts.info('viewer-saved', { size: formatSize(written), path });
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }
</script>

<svelte:window onkeydown={onWindowKey} />

{#snippet marked(text: string, line: number, bytes: boolean)}
  {#each pieces(text, line, bytes) as piece, i (i)}
    {#if piece.hit === null}{piece.text}{:else}<mark data-testid="search-hit" class:current={piece.hit === active}
        >{piece.text}</mark
      >{/if}
  {/each}
{/snippet}

{#snippet treeRow(i: number)}
  {@const row = treeRows[i]}
  <span class="tree" style:padding-inline-start="{row.depth * 2}ch">
    {#if row.path !== null}
      {@const path = row.path}
      <button
        class="fold"
        aria-expanded={!row.folded}
        aria-label={t(row.folded ? 'viewer-unfold' : 'viewer-fold')}
        onclick={() => toggleFold(path)}><span aria-hidden="true">{row.folded ? '▸' : '▾'}</span></button
      >
    {:else}<span class="fold"></span>{/if}{#if byLine.has(i)}{@render marked(rowText(row), i, false)}{:else}{#if row.key !== null}<span
          class="key">{JSON.stringify(row.key)}</span
        >:&#32;{/if}<span class={row.kind}>{row.value}</span>{row.comma ? ',' : ''}{/if}
  </span>
{/snippet}

{#snippet textRow(i: number)}
  {@const line = pages[textMode].get(i)}
  {#if line === undefined}<span class="pending">…</span>{:else}{@render marked(line, i, true)}{/if}
{/snippet}

{#snippet hexRow(i: number)}
  {@const bytes = hex.get(i)}
  <span class="offset">{(i * HEX_WIDTH).toString(16).padStart(8, '0')}</span>
  {#if bytes}<span class="hex">{hexOf(bytes)}</span><span class="ascii">{asciiOf(bytes)}</span>{/if}
{/snippet}

<div class="body">
  {#if len === 0}
    <p class="note" data-testid="resp-empty">{t('viewer-empty')}</p>
  {:else}
    <div class="toolbar">
      <div class="modes" role="group" aria-label={t('viewer-modes')}>
        {#each modes as m (m)}
          <button data-testid="view-{m}" aria-pressed={mode === m} onclick={() => (mode = m)}>{t(`viewer-mode-${m}`)}</button>
        {/each}
      </div>
      {#if paged}
        <span class="paged" data-testid="resp-paged" title={t('viewer-paged-hint')}>
          {t('viewer-paged', { size: formatSize(len) })}
        </span>
      {/if}
      <span class="spacer"></span>
      {#if isText}
        <button
          class="icon"
          title={t('viewer-search', { combo: comboLabel(FIND) })}
          aria-label={t('viewer-search', { combo: comboLabel(FIND) })}
          onclick={openSearch}
        >
          <svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="7" cy="7" r="4.5" /><path d="M10.5 10.5 14 14" /></svg>
        </button>
      {/if}
      <button
        class="icon"
        data-testid="resp-wrap"
        aria-pressed={wrap}
        title={t('viewer-wrap')}
        aria-label={t('viewer-wrap')}
        onclick={() => (wrap = !wrap)}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 4h12M2 8h9a2 2 0 0 1 0 4H8m1.5-1.5L8 12l1.5 1.5M2 12h3" /></svg>
      </button>
      {#if isText}
        <button class="icon" data-testid="resp-copy" title={t('viewer-copy')} aria-label={t('viewer-copy')} onclick={copy}>
          <svg viewBox="0 0 16 16" aria-hidden="true"><rect x="5" y="5" width="8.5" height="8.5" rx="1.5" /><path d="M3 10.5V3.5A1 1 0 0 1 4 2.5h6.5" /></svg>
        </button>
      {/if}
      <button class="icon" data-testid="resp-save" title={t('viewer-save')} aria-label={t('viewer-save')} onclick={saveBody}>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.5v8m-3-3 3 3 3-3M3 12.5v1h10v-1" /></svg>
      </button>
    </div>

    {#if searchOpen && searchable}
      <div class="search" role="search">
        <input
          bind:this={searchInput}
          data-testid="resp-search"
          type="search"
          placeholder={t('viewer-search-placeholder')}
          aria-label={t('viewer-search-placeholder')}
          aria-invalid={searchError !== null}
          value={pattern}
          oninput={(e) => {
            pattern = e.currentTarget.value;
            current = 0;
          }}
          onkeydown={onSearchKey}
        />
        <button
          class="regex"
          data-testid="resp-search-regex"
          aria-pressed={regex}
          title={t('viewer-search-regex')}
          aria-label={t('viewer-search-regex')}
          onclick={() => {
            regex = !regex;
            current = 0;
          }}>.*</button
        >
        <span class="count" class:error={searchError !== null} aria-live="polite">
          {#if searchError}{searchError}{:else if pattern}{hits.length
              ? t('viewer-search-count', { current: active + 1, total: hits.length })
              : t('viewer-search-none')}{/if}
        </span>
        <button class="icon" title={t('viewer-search-close')} aria-label={t('viewer-search-close')} onclick={closeSearch}>
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m4 4 8 8m0-8-8 8" /></svg>
        </button>
      </div>
    {/if}

    <div class="content">
      {#if mode === 'preview'}
        {#if preview === 'html' && previewHtml !== null}
          <iframe data-testid="preview-frame" class="frame" sandbox="" srcdoc={previewHtml} title={t('viewer-preview-title')}></iframe>
        {:else if previewUrl && preview === 'pdf'}
          <iframe data-testid="preview-frame" class="frame" src={previewUrl} title={t('viewer-preview-title')}></iframe>
        {:else if previewUrl && preview === 'image'}
          <div class="media"><img data-testid="preview-img" src={previewUrl} alt={t('viewer-preview-title')} /></div>
        {:else if previewUrl && preview === 'audio'}
          <div class="media"><audio controls src={previewUrl}></audio></div>
        {:else if previewUrl && preview === 'video'}
          <!-- svelte-ignore a11y_media_has_caption -->
          <div class="media"><video controls src={previewUrl}></video></div>
        {:else}
          <p class="note" aria-busy="true">{t('viewer-loading')}</p>
        {/if}
      {:else if mode === 'hex'}
        <VirtualLines bind:this={lines} total={hexRows} numbers={false} row={hexRow} onrange={(s, e) => hex.ensure(s, e)} />
      {:else if useTree && tree === undefined}
        <p class="note" aria-busy="true">{t('viewer-loading')}</p>
      {:else if treeShown}
        <VirtualLines bind:this={lines} total={treeRows.length} {wrap} row={treeRow} />
      {:else}
        {@const source = pages[textMode]}
        {#key textMode}
          <VirtualLines bind:this={lines} total={source.total ?? 0} {wrap} row={textRow} onrange={(s, e) => source.ensure(s, e)} />
        {/key}
      {/if}
    </div>
  {/if}
</div>

<style>
  .body {
    display: flex;
    flex-direction: column;
    block-size: 100%;
    min-block-size: 0;
  }
  .toolbar,
  .search {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.375rem 0.75rem;
    border-block-end: 1px solid var(--border);
  }
  .modes {
    display: inline-flex;
    padding: 0.125rem;
    border-radius: var(--radius);
    background: var(--surface-2);
  }
  .modes button {
    padding: 0.125rem 0.625rem;
    border-color: transparent;
    background: transparent;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .modes button[aria-pressed='true'] {
    background: var(--bg);
    color: var(--text);
    box-shadow: 0 1px 2px oklch(0.2 0.01 250 / 0.12);
  }
  .paged {
    margin-inline-start: 0.5rem;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .spacer {
    flex: 1;
  }
  button.icon[aria-pressed='true'],
  .regex[aria-pressed='true'] {
    background: var(--selection);
    color: var(--text);
  }
  .search input {
    flex: 1;
    max-inline-size: 24rem;
    font-family: var(--editor-font);
  }
  .search input[aria-invalid='true'] {
    border-color: var(--danger);
  }
  .regex {
    padding: 0.125rem 0.5rem;
    font-family: var(--editor-font);
  }
  .count {
    margin-inline: 0.5rem;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }
  .count.error {
    color: var(--danger);
  }
  .content {
    flex: 1;
    min-block-size: 0;
  }
  .note {
    margin: 2rem auto;
    max-inline-size: 40ch;
    text-align: center;
    color: var(--text-muted);
  }
  mark {
    border-radius: 2px;
    background: oklch(0.85 0.15 90 / 0.55);
    color: inherit;
  }
  mark.current {
    background: oklch(0.75 0.17 60 / 0.8);
  }
  .fold {
    display: inline-block;
    inline-size: 1.25em;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    line-height: inherit;
    text-align: center;
  }
  .fold:hover {
    background: transparent;
    color: var(--text);
  }
  .key {
    color: oklch(0.55 0.13 300);
  }
  .string {
    color: oklch(0.55 0.13 150);
  }
  .number {
    color: oklch(0.58 0.13 245);
  }
  .literal {
    color: oklch(0.6 0.14 50);
  }
  :global(:root[data-theme='dark']) .key {
    color: oklch(0.78 0.11 300);
  }
  :global(:root[data-theme='dark']) .string {
    color: oklch(0.8 0.12 150);
  }
  :global(:root[data-theme='dark']) .number {
    color: oklch(0.8 0.1 245);
  }
  :global(:root[data-theme='dark']) .literal {
    color: oklch(0.8 0.12 60);
  }
  .pending,
  .offset {
    color: var(--text-muted);
  }
  .offset {
    padding-inline: 0.75rem 1.25rem;
  }
  .ascii {
    margin-inline-start: 1.25rem;
    color: var(--text-muted);
  }
  .frame {
    display: block;
    inline-size: 100%;
    block-size: 100%;
    border: 0;
    background: white;
  }
  .media {
    display: grid;
    place-items: center;
    block-size: 100%;
    padding: 1rem;
    box-sizing: border-box;
    overflow: auto;
  }
  .media img,
  .media video {
    max-inline-size: 100%;
    max-block-size: 100%;
  }
</style>
