<script module lang="ts">
  import type { SnippetLang } from '../../bindings';

  /** `SnippetLang::ALL` order. */
  const LANGS: SnippetLang[] = [
    'curl',
    'httpie',
    'wget',
    'rust-reqwest',
    'js-fetch',
    'python-requests',
    'go-nethttp',
    'php',
    'java',
    'csharp',
    'swift',
    'kotlin',
  ];

  /** Language picked last in this session; the next dialog opens on it. */
  let lastLang = $state<SnippetLang>('curl');
</script>

<script lang="ts">
  import type { Snippet } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { toasts } from '../../stores/toasts';
  import Modal from '../common/Modal.svelte';

  // Request `id` as code: the engine renders the snippet for the chosen language; the dialog shows it,
  // its warnings, and copies the text.
  let { id, onclose }: { id: string; onclose: () => void } = $props();

  const uid = $props.id();
  let snippet = $state<Snippet | null>(null);

  // Re-render whenever the request or the language changes; a late answer for an older pick is dropped.
  $effect(() => {
    const lang = lastLang;
    const request = id;
    let current = true;
    snippet = null;
    ipc.call('request_export_snippet', { id: request, lang }).then(
      (s) => {
        if (current) snippet = s;
      },
      (e) => {
        if (current) toasts.error(errorInfo(e));
      },
    );
    return () => {
      current = false;
    };
  });

  async function copy() {
    if (!snippet) return;
    try {
      await navigator.clipboard.writeText(snippet.text);
      toasts.info('export-copied');
    } catch (e) {
      toasts.error(errorInfo(e));
    }
  }
</script>

<Modal title={t('export-snippet-title')} testid="snippet-dialog" {onclose}>
  <div class="body">
    <select data-testid="snippet-lang" aria-label={t('export-snippet-title')} bind:value={lastLang}>
      {#each LANGS as lang (lang)}
        <option value={lang}>{t(`export-lang-${lang}`)}</option>
      {/each}
    </select>
    <pre class="code" data-testid="snippet-code" data-selectable aria-busy={snippet === null}>{snippet?.text ?? ''}</pre>
    {#if snippet && snippet.warnings.length > 0}
      <h3 id="{uid}-warnings">{t('export-warnings-title')}</h3>
      <ul class="warnings" aria-labelledby="{uid}-warnings">
        {#each snippet.warnings as w, i (i)}
          <li data-testid="snippet-warning" data-code={w.code}>{tCode(w.code, w.args)}</li>
        {/each}
      </ul>
    {/if}
  </div>
  {#snippet footer()}
    <button type="button" class="primary" data-testid="snippet-copy" disabled={!snippet} onclick={copy}>
      {t('export-copy')}
    </button>
  {/snippet}
</Modal>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }
  select {
    align-self: flex-start;
  }
  .code {
    margin: 0;
    padding: var(--space-5);
    overflow: auto;
    max-block-size: 50vh;
    line-height: var(--line-height-code);
    font-family: var(--font-mono);
    font-size: var(--font-size-small);
    white-space: pre;
    background: var(--color-surface-2);
    border: var(--border-width) solid var(--color-border);
    border-radius: var(--radius-md);
  }
  h3 {
    margin: 0;
    font-size: var(--font-size-chrome);
    font-weight: var(--font-weight-semibold);
  }
  ul {
    margin: 0;
    padding-inline-start: var(--space-5);
  }
  .warnings {
    color: var(--color-text-muted);
  }
</style>
