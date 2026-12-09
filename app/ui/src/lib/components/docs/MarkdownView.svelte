<script lang="ts">
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';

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
      .catch((e) => notify.error(errorInfo(e)));
  });

  function linkOf(e: Event): HTMLAnchorElement | null {
    return (e.target as Element | null)?.closest?.('a') ?? null;
  }

  function onclick(e: MouseEvent) {
    const link = linkOf(e);
    if (!link) return;
    e.preventDefault();
    const url = link.getAttribute('href') ?? '';
    if (/^https?:/i.test(url)) ipc.call('app_open_link', { url }).catch((err) => notify.error(errorInfo(err)));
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
    color: var(--fg);
    line-height: var(--lh-normal);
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
    font-weight: var(--fw-semibold);
    line-height: var(--lh-tight);
    margin-block: var(--s3) var(--s15);
  }
  .markdown :global(h1) {
    font-size: var(--fs-title);
  }
  .markdown :global(h2),
  .markdown :global(h3) {
    font-size: var(--fs-chrome);
  }
  .markdown :global(p),
  .markdown :global(ul),
  .markdown :global(ol),
  .markdown :global(blockquote),
  .markdown :global(pre),
  .markdown :global(table) {
    margin-block: 0 var(--s2);
  }
  .markdown :global(p),
  .markdown :global(li) {
    color: var(--fg-2);
  }
  .markdown :global(ul),
  .markdown :global(ol) {
    padding-inline-start: var(--s4);
  }
  .markdown :global(a) {
    color: var(--link);
    text-decoration: none;
  }
  .markdown :global(a:hover) {
    text-decoration: underline;
  }
  .markdown :global(code) {
    font-family: var(--mono);
    font-size: var(--fs-mono);
    background: var(--fill-1);
    border-radius: var(--r-xs);
    padding-inline: var(--s05);
  }
  .markdown :global(pre) {
    background: var(--bg-2);
    border: var(--hairline) solid var(--sep);
    border-radius: var(--r-sm);
    padding: var(--s2) var(--s3);
    overflow: auto;
    line-height: var(--lh-code);
  }
  .markdown :global(pre code) {
    padding: 0;
    background: none;
  }
  .markdown :global(blockquote) {
    border-inline-start: calc(var(--hairline) * 2) solid var(--sep-strong);
    padding-inline-start: var(--s3);
    color: var(--fg-2);
  }
  .markdown :global(table) {
    border-collapse: separate;
    border-spacing: 0;
    border: var(--hairline) solid var(--sep);
    border-radius: var(--r-sm);
    overflow: hidden;
  }
  .markdown :global(th),
  .markdown :global(td) {
    padding: var(--s1) var(--s2);
    text-align: start;
    border-block-end: var(--hairline) solid var(--sep);
  }
  .markdown :global(tr:last-child td) {
    border-block-end: none;
  }
  .markdown :global(th) {
    font-size: var(--fs-small);
    font-weight: var(--fw-semibold);
    color: var(--fg-2);
    background: var(--bg-2);
  }
</style>
