<script lang="ts">
  import { save as saveDialog } from '@tauri-apps/plugin-dialog';
  import { onDestroy, tick, untrack, type Snippet } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import type { ResponseView_Serialize, SearchHit, TextMode } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { formatSize } from '../../i18n/format';
  import { availability, executeCommand, type CommandId } from '../../commands';
  import { errorInfo, ipc } from '../../ipc';
  import { disposeContextMenus, openContextMenu } from '../../native-menu';
  import { isMac } from '../../shortcuts';
  import { settings } from '../../stores/settings';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Empty from '../../ui/Empty.svelte';
  import Menu from '../../ui/Menu.svelte';
  import type { MenuItem } from '../../ui/menu';
  import PopUp from '../../ui/PopUp.svelte';
  import ToolbarButton from '../../ui/ToolbarButton.svelte';
  import { flatten, parseJson, rowText, type TreeRow } from './json-tree';
  import { Pages } from './pages.svelte';
  import VirtualLines from './VirtualLines.svelte';

  // Body of one completed response (the parent re-creates this view per response). Text is read in
  // pages through `response_text`; only bodies within the display limit are loaded whole (JSON tree,
  // copy, preview). The sub-bar holds the "View as" pop-up, the parent's filter field and the actions;
  // the compare action shows the parent's compare control, and the parent's panels open between the
  // bars and the body.
  let {
    tabId,
    view,
    filter,
    compare,
    panels,
    onsaveexample,
  }: {
    tabId: string;
    view: ResponseView_Serialize;
    filter?: Snippet;
    compare?: Snippet;
    panels?: Snippet;
    /** Save this response as an example of the request; no action when absent. */
    onsaveexample?: () => void;
  } = $props();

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
  const MODES: Mode[] = ['pretty', 'raw', 'preview', 'hex'];
  type Preview = 'html' | 'image' | 'pdf' | 'audio' | 'video';
  /** A match at `line`; `start..end` are chars in tree rows, UTF-8 bytes in engine lines. */
  type Hit = SearchHit;

  const len = $derived(view.body.len);
  const mime = $derived(view.body.mime?.split(';')[0].trim().toLowerCase() ?? '');
  const isText = $derived(view.body.is_text);
  const isJson = $derived(mime === 'application/json' || mime.endsWith('+json'));
  /** The body's format as a short word after the view pop-up ("JSON", "XML"), from its media type. */
  const format = $derived(mime.split('/')[1]?.split('+').at(-1)?.toUpperCase() ?? '');
  const preview = $derived(previewKind(mime));
  const paged = $derived(len > ($settings?.display_limit_bytes ?? DEFAULT_LIMIT));
  /** Views this body can be shown in; the others stay listed, disabled. */
  const modes = $derived<Mode[]>([
    ...(isText ? (['pretty', 'raw'] as const) : []),
    ...(preview ? (['preview'] as const) : []),
    'hex',
  ]);
  let compareOpen = $state(false);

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
      // Sized once: after an await the parent may already have dropped this response's `view`.
      const out = new Uint8Array(len);
      for (let offset = 0; offset < out.length; offset += CHUNK) {
        const part = await ipc.call('response_bytes', { tabId, offset, len: Math.min(CHUNK, out.length - offset) });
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
        notify.error(errorInfo(e));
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
  /** Match case (`Aa`): off finds `Roles` for `roles`. */
  let matchCase = $state(false);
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
      re = new RegExp(regex ? pattern : escapeRegex(pattern), matchCase ? 'g' : 'gi');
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
    const query = { mode: textMode, pattern, regex, case_sensitive: matchCase };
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
      (e) => notify.error(errorInfo(e)),
    );
  });

  onDestroy(() => {
    if (previewUrl) URL.revokeObjectURL(previewUrl);
    disposeContextMenus();
  });

  // --- copy / save ---

  async function copy() {
    try {
      await navigator.clipboard.writeText(utf8.decode(await allBytes()));
      notify.status('viewer-copied');
    } catch (e) {
      notify.error(errorInfo(e));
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
      notify.status('viewer-saved', { size: formatSize(written), path });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  // --- share menu: the actions that hand the request or its response on ---

  type ShareItem = MenuItem & { run: () => unknown };
  let shareItems = $state<ShareItem[] | null>(null);
  let shareActive = $state(-1);
  let shareEl = $state<HTMLElement>();

  function shareCommand(id: CommandId, key: string): ShareItem {
    return {
      id: `share-${id}-${tabId}`,
      label: t(key),
      testid: `resp-share-${id}`,
      disabled: !availability(id).enabled,
      run: () => executeCommand(id),
    };
  }

  function toggleShare() {
    if (shareItems) {
      shareItems = null;
      return;
    }
    // The button takes focus, so its pane is the focused one the request commands act on.
    shareEl?.querySelector('button')?.focus();
    shareActive = -1;
    shareItems = [
      shareCommand('copy-curl', 'viewer-share-curl'),
      { id: `share-copy-${tabId}`, label: t('viewer-share-copy'), testid: 'resp-share-copy', disabled: len === 0 || !isText, run: copy },
      { id: `share-save-${tabId}`, label: t('viewer-share-save'), testid: 'resp-share-save', disabled: len === 0, run: saveBody },
      shareCommand('request-code', 'viewer-share-snippet'),
    ];
  }

  function pickShare(item: ShareItem) {
    shareItems = null;
    void item.run();
  }

  function onShareKey(e: KeyboardEvent) {
    if (!shareItems) return;
    const enabled = shareItems.flatMap((item, i) => (item.disabled ? [] : [i]));
    if (e.key === 'Escape') {
      e.preventDefault();
      shareItems = null;
    } else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && enabled.length) {
      e.preventDefault();
      const at = enabled.indexOf(shareActive);
      const next = e.key === 'ArrowDown' ? at + 1 : (at < 0 ? enabled.length : at) - 1;
      shareActive = enabled[(next + enabled.length) % enabled.length];
    } else if ((e.key === 'Enter' || e.key === ' ') && shareActive >= 0) {
      e.preventDefault();
      pickShare(shareItems[shareActive]);
    }
  }

  function onWindowPointer(e: PointerEvent) {
    if (shareItems && !shareEl?.contains(e.target as Node)) shareItems = null;
  }

  // --- context menu: the toolbar's copy and save, find, and wrapping long lines ---

  function openMenu(e: MouseEvent) {
    void openContextMenu(e, [
      { id: 'viewer-copy', label: t('viewer-copy'), enabled: isText && mode !== 'hex', action: copy },
      { id: 'viewer-save', label: t('viewer-save'), action: saveBody },
      { id: 'viewer-find', label: t('viewer-menu-find'), enabled: isText, action: openSearch },
      {
        id: 'viewer-wrap',
        label: t('viewer-wrap'),
        checked: wrap,
        action: () => {
          wrap = !wrap;
        },
      },
    ]);
  }

  /** Syntax kind coloured by the code tokens `--c-*`; punctuation stays plain. */
  function syntaxOf(row: { kind: TreeRow['kind']; value: string }): 'string' | 'number' | 'boolean' | 'null' | undefined {
    if (row.kind === 'literal') return row.value === 'null' ? 'null' : 'boolean';
    return row.kind === 'punct' ? undefined : row.kind;
  }
</script>

<svelte:window onkeydown={onWindowKey} onpointerdown={onWindowPointer} />

{#snippet marked(text: string, line: number, bytes: boolean)}
  {#each pieces(text, line, bytes) as piece, i (i)}
    {#if piece.hit === null}{piece.text}{:else}<mark data-testid="search-hit" class:current={piece.hit === active}
        >{piece.text}</mark
      >{/if}
  {/each}
{/snippet}

{#snippet treeValue(row: TreeRow)}
  {#if row.items}[{#each row.items as item, k (k)}{k > 0 ? ', ' : ''}<span data-syntax={syntaxOf(item)}>{item.value}</span>{/each}]{:else if row.folded}{row.value[0]}&#32;<span
      data-syntax="dim">… {row.size}</span
    >&#32;{row.value.at(-1)}{:else}<span data-syntax={syntaxOf(row)}>{row.value}</span>{/if}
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
    {/if}{#if byLine.has(i)}{@render marked(rowText(row), i, false)}{:else}{#if row.key !== null}<span
          data-syntax="key">{JSON.stringify(row.key)}</span
        >:&#32;{/if}{@render treeValue(row)}{row.comma ? ',' : ''}{/if}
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
  <div class="bar sub">
    {#if len > 0}
      <PopUp
        plain
        size="sm"
        testid="resp-view"
        aria-label={t('viewer-modes')}
        options={MODES.map((m) => ({ value: m, label: t(`viewer-mode-${m}`), disabled: !modes.includes(m) }))}
        bind:value={mode}
      />
      {#if format.length > 0 && format.length <= 4}<span class="cap" data-testid="resp-format">{format}</span>{/if}
      {#if paged}
        <span class="cap" data-testid="resp-paged" title={t('viewer-paged-hint')}>
          {t('viewer-paged', { size: formatSize(len) })}
        </span>
      {/if}
    {/if}
    <!-- The filter and the actions sit at the end; wrapping long lines is in the body's context menu. -->
    <span class="sp"></span>
    {#if len > 0}{@render filter?.()}{/if}
    {#if compare && compareOpen}{@render compare()}{/if}
    <span class="acts sm" role="toolbar" aria-label={t('viewer-actions')}>
      <!-- Find in the body stays on Mod+F and the context menu, as in the mockup's toolbar. -->
      {#if len > 0}
        {#if isText}
          <ToolbarButton icon="copy" testid="resp-copy" label={t('viewer-copy')} onclick={copy} />
        {/if}
        <ToolbarButton icon="arrow-down-to-line" testid="resp-save" label={t('viewer-save')} onclick={saveBody} />
      {/if}
      {#if onsaveexample}
        <ToolbarButton icon="bookmark" testid="resp-save-example" label={t('viewer-save-example')} onclick={onsaveexample} />
      {/if}
      {#if compare}
        <ToolbarButton
          icon="arrow-left-right"
          testid="resp-compare"
          pressed={compareOpen}
          label={t('viewer-compare')}
          onclick={() => (compareOpen = !compareOpen)}
        />
      {/if}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <span class="share" bind:this={shareEl} onkeydown={onShareKey}>
        <ToolbarButton icon="share" testid="resp-share" label={t('viewer-share')} expanded={shareItems !== null} onclick={toggleShare} />
        {#if shareItems}
          <div class="share-menu">
            <Menu inline items={shareItems} active={shareActive} label={t('viewer-share')} testid="resp-share-menu" onpick={pickShare} />
          </div>
        {/if}
      </span>
    </span>
  </div>

  {#if len === 0}
    <Empty data-testid="resp-body-empty">{t('viewer-empty')}</Empty>
  {:else}
    {#if searchOpen && searchable}
      <div class="bar find" role="search">
        <span class="query"><label class={['fld', searchError !== null && 'err']}>
          <input
            bind:this={searchInput}
            data-testid="resp-search"
            type="text"
            spellcheck="false"
            autocomplete="off"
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
        </label></span>
        <Button
          variant="icon"
          testid="resp-search-regex"
          checked={regex}
          title={t('viewer-search-regex')}
          onclick={() => {
            regex = !regex;
            current = 0;
          }}><span class="mono">.*</span></Button
        >
        <Button
          variant="icon"
          testid="resp-search-case"
          checked={matchCase}
          title={t('viewer-search-case')}
          onclick={() => {
            matchCase = !matchCase;
            current = 0;
          }}><span class="case">{t('viewer-search-case-glyph')}</span></Button
        >
        <span class={['cap', 'count', searchError !== null && 'error']} data-testid="resp-search-count" aria-live="polite">
          {#if searchError}{searchError}{:else if pattern}{t('viewer-search-count', { current: active + 1, total: hits.length })}{/if}
        </span>
        <span class="sp"></span>
        <Button variant="icon" testid="resp-search-prev" title={t('viewer-search-prev')} disabled={!hits.length} onclick={() => step(-1)}
          >‹</Button
        >
        <Button variant="icon" testid="resp-search-next" title={t('viewer-search-next')} disabled={!hits.length} onclick={() => step(1)}
          >›</Button
        >
        <Button testid="resp-search-done" onclick={closeSearch}>{t('viewer-search-done')}</Button>
      </div>
    {/if}

    {@render panels?.()}

    <!-- The native menu only repeats toolbar actions, so the area needs no role of its own. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="content" data-testid="response-body" data-wrap={wrap || undefined} data-selectable oncontextmenu={openMenu}>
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
          <Empty aria-busy="true">{t('viewer-loading')}</Empty>
        {/if}
      {:else if mode === 'hex'}
        <VirtualLines bind:this={lines} total={hexRows} numbers={false} row={hexRow} onrange={(s, e) => hex.ensure(s, e)} />
      {:else if useTree && tree === undefined}
        <Empty aria-busy="true">{t('viewer-loading')}</Empty>
      {:else if treeShown}
        <!-- Unwrapped, long lines (an XML envelope) scroll sideways on purpose: `hscroll` marks that. -->
        <VirtualLines bind:this={lines} total={treeRows.length} {wrap} hscroll={!wrap} row={treeRow} />
      {:else}
        {@const source = pages[textMode]}
        {#key textMode}
          <VirtualLines bind:this={lines} total={source.total ?? 0} {wrap} hscroll={!wrap} row={textRow} onrange={(s, e) => source.ensure(s, e)} />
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
  /* The share menu drops below its button, aligned to the button's end. */
  .share {
    position: relative;
    display: flex;
  }
  .share-menu {
    position: absolute;
    inset-block-start: 100%;
    inset-inline-end: 0;
    z-index: var(--z-menu);
    margin-block-start: var(--s05);
  }
  .find {
    gap: var(--s15);
    background: var(--bg-2);
    border-block-start: var(--hairline) solid var(--sep);
  }
  /* The option toggles (regular expression, match case) read small. */
  .find .mono,
  .find .case {
    font-size: var(--fs-small);
  }
  /* The find field's width; the field fills it. */
  .query {
    display: grid;
    inline-size: calc(var(--s8) * 6.875);
    min-inline-size: 0;
  }
  .count {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .count.error {
    color: var(--err);
  }
  .content {
    flex: 1 1 0;
    min-block-size: 0;
    padding-block-start: var(--s05);
  }
  mark {
    border-radius: var(--r-xs);
    background: var(--find);
    color: inherit;
  }
  mark.current {
    background: var(--find-current);
  }
  /* Fold arrows sit in the margin left of the row's text and show while the pointer is over the code. */
  .fold {
    position: absolute;
    inline-size: calc(var(--s1) * 3.5);
    margin-inline-start: calc(var(--s1) * -3.5);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--fg-2);
    line-height: inherit;
    text-align: center;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .content:hover .fold,
  .fold:focus-visible {
    opacity: 1;
  }
  .fold:hover {
    background: transparent;
    color: var(--fg);
  }
  [data-syntax=dim] {
    color: var(--c-dim);
  }
  [data-syntax=key] {
    color: var(--c-key);
  }
  [data-syntax=string] {
    color: var(--c-str);
  }
  [data-syntax=number] {
    color: var(--c-num);
  }
  [data-syntax=boolean] {
    color: var(--c-bool);
  }
  [data-syntax=null] {
    color: var(--c-null);
  }
  .pending,
  .offset {
    color: var(--fg-2);
  }
  .offset {
    padding-inline: var(--s3) var(--s4);
  }
  .ascii {
    margin-inline-start: var(--s4);
    color: var(--fg-2);
  }
  .frame {
    display: block;
    inline-size: 100%;
    block-size: 100%;
    border: 0;
    background: var(--bg-2);
  }
  .media {
    display: grid;
    place-items: center;
    block-size: 100%;
    padding: var(--s4);
    box-sizing: border-box;
    overflow: auto;
  }
  .media img,
  .media video {
    max-inline-size: 100%;
    max-block-size: 100%;
  }
</style>
