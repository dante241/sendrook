<script lang="ts">
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';

  // Renders a Markdown description. The renderer (and its libraries) loads on first use; the HTML it
  // returns is already sanitised. Links never navigate the webview: http(s) ones open in the browser.
  let { source }: { source: string } = $props();

  let html = $state('');
  let latest = 0;

  $effect(() => {
    const text = source;
    const ticket = ++latest;
    import('../../markdown')
      .then((m) => m.renderMarkdown(text))
      .then((out) => {
        if (ticket === latest) html = out;
      })
      .catch((e) => toasts.error(errorInfo(e)));
  });

  function linkOf(e: Event): HTMLAnchorElement | null {
    return (e.target as Element | null)?.closest?.('a') ?? null;
  }

  function onclick(e: MouseEvent) {
    const link = linkOf(e);
    if (!link) return;
    e.preventDefault();
    const url = link.getAttribute('href') ?? '';
    if (/^https?:/i.test(url)) ipc.call('app_open_link', { url }).catch((err) => toasts.error(errorInfo(err)));
  }

  // The webview's own link actions (its context menu's "Open Link", a middle click) would navigate it.
  function blockLink(e: MouseEvent) {
    if (linkOf(e)) e.preventDefault();
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<!-- Delegated handler: the links inside are the interactive elements; Enter on a link fires click too. -->
<div class="markdown" data-testid="markdown-view" {onclick} oncontextmenu={blockLink} onauxclick={blockLink}>
  <!-- Sanitised by renderMarkdown (DOMPurify allowlist). -->
  {@html html}
</div>

<style>
  .markdown {
    color: var(--color-text);
    line-height: var(--line-height-normal);
    overflow-wrap: anywhere;
  }
  .markdown :global(:first-child) {
    margin-block-start: 0;
  }
  .markdown :global(:last-child) {
    margin-block-end: 0;
  }
  .markdown :global(h1),
  .markdown :global(h2),
  .markdown :global(h3) {
    font-weight: var(--font-weight-semibold);
    line-height: var(--line-height-tight);
    margin-block: var(--space-4) var(--space-2);
  }
  .markdown :global(h1) {
    font-size: var(--font-size-large);
  }
  .markdown :global(p),
  .markdown :global(ul),
  .markdown :global(ol),
  .markdown :global(blockquote),
  .markdown :global(pre),
  .markdown :global(table) {
    margin-block: 0 var(--space-3);
  }
  .markdown :global(ul),
  .markdown :global(ol) {
    padding-inline-start: var(--space-5);
  }
  .markdown :global(a) {
    color: var(--color-link);
  }
  .markdown :global(code) {
    font-family: var(--font-mono);
    font-size: var(--font-size-small);
    background: var(--color-surface-2);
    border-radius: var(--radius-sm);
    padding-inline: var(--space-1);
  }
  .markdown :global(pre) {
    background: var(--color-surface-2);
    border-radius: var(--radius-md);
    padding: var(--space-3);
    overflow: auto;
    line-height: var(--line-height-code);
  }
  .markdown :global(pre code) {
    padding: 0;
    background: none;
  }
  .markdown :global(blockquote) {
    border-inline-start: var(--border-width) solid var(--color-border-strong);
    padding-inline-start: var(--space-3);
    color: var(--color-text-muted);
  }
  .markdown :global(table) {
    border-collapse: collapse;
  }
  .markdown :global(th),
  .markdown :global(td) {
    border: var(--border-width) solid var(--color-border);
    padding: var(--space-1) var(--space-2);
    text-align: start;
  }
  .markdown :global(th) {
    font-weight: var(--font-weight-semibold);
  }
</style>
