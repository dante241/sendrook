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
  import { tick } from 'svelte';
  import type { Snippet } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Sheet from '../../ui/Sheet.svelte';

  // Request `id` as code: the languages on the left, the snippet the engine renders for the chosen one
  // on the right (selectable), its warnings, and Copy.
  let { id, onclose }: { id: string; onclose: () => void } = $props();

  const uid = $props.id();
  let snippet = $state<Snippet | null>(null);
  let list: HTMLElement;

  const lines = $derived(snippet ? snippet.text.split('\n') : []);

  // Re-render whenever the request or the language changes; a late answer for an older pick is dropped.
  $effect(() => {
    const lang = lastLang;
    const request = id;
    let current = true;
    snippet = null;
    ipc.call('request_export_snippet', { id: request, lang, resolve: true }).then(
      (s) => {
        if (current) snippet = s;
      },
      (e) => {
        if (current) notify.error(errorInfo(e));
      },
    );
    return () => {
      current = false;
    };
  });

  const STEP: Record<string, number> = { ArrowUp: -1, ArrowDown: 1 };

  /** Arrows pick the previous / next language, Home / End the first / last; focus follows. */
  async function onkeydown(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const at = LANGS.indexOf(lastLang);
    const n = LANGS.length;
    const to = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : e.key in STEP ? Math.min(n - 1, Math.max(0, at + STEP[e.key])) : null;
    if (to === null) return;
    e.preventDefault();
    lastLang = LANGS[to];
    await tick();
    list.querySelectorAll<HTMLElement>('[role="option"]')[to]?.focus();
  }

  async function copy() {
    if (!snippet) return;
    try {
      await navigator.clipboard.writeText(snippet.text);
      notify.status('export-copied');
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

<Sheet title={t('export-snippet-title')} width="lg" testid="snippet-dialog" {onclose}>
  <div class="split">
    <div class="side langs">
      <div class="sec" id="{uid}-langs">{t('export-snippet-languages')}</div>
      <div role="listbox" aria-labelledby="{uid}-langs" tabindex="-1" bind:this={list} {onkeydown}>
        {#each LANGS as lang (lang)}
          <button
            type="button"
            role="option"
            class={['row', lang === lastLang && 'on']}
            aria-selected={lang === lastLang}
            tabindex={lang === lastLang ? 0 : -1}
            data-testid="snippet-lang-{lang}"
            onclick={() => (lastLang = lang)}
          >
            {t(`export-lang-${lang}`)}
          </button>
        {/each}
      </div>
    </div>
    <div class="pane">
      <div class="bar"><b>{t(`export-lang-${lastLang}`)}</b></div>
      <div class="code" data-testid="snippet-code" data-selectable aria-busy={snippet === null}>
        {#each lines as line, i (i)}
          <div class="cl"><span class="no">{i + 1}</span><span>{line}</span></div>
        {/each}
      </div>
      {#if snippet && snippet.warnings.length > 0}
        <h3 id="{uid}-warnings">{t('export-warnings-title')}</h3>
        <ul class="warnings" aria-labelledby="{uid}-warnings">
          {#each snippet.warnings as w, i (i)}
            <li data-testid="snippet-warning" data-code={w.code}>{tCode(w.code, w.args)}</li>
          {/each}
        </ul>
      {/if}
      <div class="bar bot"><Icon name="lock" size={12} />{t('export-snippet-secret-note')}</div>
    </div>
  </div>
  {#snippet footer()}
    <Button testid="snippet-done" onclick={onclose}>{t('export-done')}</Button>
    <Button variant="default" testid="snippet-copy" disabled={!snippet} onclick={copy}>{t('export-copy')}</Button>
  {/snippet}
</Sheet>

<style>
  .split {
    display: flex;
    gap: var(--s3);
    block-size: calc(var(--s1) * 110);
  }
  .langs {
    flex: 0 0 calc(var(--s1) * 50);
    margin: 0;
    padding: var(--s2);
    overflow: auto;
  }
  .pane {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    border-radius: var(--r-sm);
    overflow: hidden;
  }
  .code {
    flex: 1;
    overflow: auto;
    padding: var(--s2) 0;
  }
  h3 {
    margin: var(--s2) var(--s3) 0;
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .warnings {
    margin: var(--s1) 0 var(--s2);
    padding-inline-start: var(--s6);
    color: var(--fg-2);
  }
</style>
