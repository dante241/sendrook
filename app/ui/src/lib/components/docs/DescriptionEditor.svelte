<script lang="ts">
  import { t } from '../../i18n';
  import { errorInfo } from '../../ipc';
  import { isMac } from '../../shortcuts';
  import { toasts } from '../../stores/toasts';
  import EmptyState from '../common/EmptyState.svelte';
  import Segmented from '../common/Segmented.svelte';
  import MarkdownView from './MarkdownView.svelte';

  // Markdown description with Edit / Preview modes. Every keystroke goes to `onchange`; when `onsave` is
  // given, Mod+S in the text area saves (a failure shows a toast and keeps the text and the edit mode).
  // Without `onsave`, Mod+S bubbles to the app's own save shortcut.
  let {
    value,
    onchange,
    onsave,
  }: { value: string; onchange: (v: string) => void; onsave?: () => Promise<void> } = $props();

  let editing = $state(false);
  let text = $state('');

  // Follow the saved value while it is shown read-only; while editing, the typed text wins.
  $effect.pre(() => {
    const v = value;
    if (!editing) text = v;
  });

  function input(e: Event) {
    text = (e.currentTarget as HTMLTextAreaElement).value;
    onchange(text);
  }

  async function keydown(e: KeyboardEvent) {
    if (!onsave) return;
    const mac = isMac();
    const mod = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
    if (!mod || e.altKey || e.shiftKey || e.key.toLowerCase() !== 's') return;
    e.preventDefault();
    e.stopPropagation();
    try {
      await onsave();
    } catch (err) {
      toasts.error(errorInfo(err));
    }
  }
</script>

<section class="editor" data-testid="desc-editor">
  <div class="modes">
    <Segmented
      label={t('docs-description-mode')}
      options={[
        { value: 'edit', label: t('docs-description-edit'), testid: 'desc-edit' },
        { value: 'preview', label: t('docs-description-preview'), testid: 'desc-preview' },
      ]}
      value={editing ? 'edit' : 'preview'}
      onchange={(mode) => (editing = mode === 'edit')}
    />
  </div>
  {#if editing}
    <textarea
      data-testid="desc-input"
      aria-label={t('docs-description-label')}
      placeholder={t('docs-description-placeholder')}
      value={text}
      oninput={input}
      onkeydown={keydown}
    ></textarea>
  {:else if text.trim()}
    <MarkdownView source={text} />
  {:else}
    <EmptyState message={t('docs-description-empty')} />
  {/if}
</section>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
  }
  .modes {
    display: flex;
  }
  textarea {
    min-block-size: calc(var(--h-lg) * 5);
    resize: vertical;
    font-family: var(--mono);
    font-size: var(--fs-small);
    line-height: var(--lh-code);
    padding: var(--s1);
    color: var(--fg);
    background: var(--bg);
    border: var(--hairline) solid var(--sep);
    border-radius: var(--r-sm);
  }
</style>
