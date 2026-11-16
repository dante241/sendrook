<script lang="ts">
  import { t } from '../../i18n';
  import { errorInfo } from '../../ipc';
  import { isMac } from '../../shortcuts';
  import { toasts } from '../../stores/toasts';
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
    <button type="button" data-testid="desc-edit" aria-pressed={editing} onclick={() => (editing = true)}>
      {t('docs-description-edit')}
    </button>
    <button type="button" data-testid="desc-preview" aria-pressed={!editing} onclick={() => (editing = false)}>
      {t('docs-description-preview')}
    </button>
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
    <p class="empty">{t('docs-description-empty')}</p>
  {/if}
</section>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .modes {
    display: flex;
    gap: var(--space-1);
  }
  .modes button {
    font-size: var(--font-size-small);
    color: var(--color-text-muted);
    background: none;
    border: var(--border-width) solid transparent;
    border-radius: var(--radius-sm);
    padding: var(--space-1) var(--space-2);
  }
  .modes button[aria-pressed='true'] {
    color: var(--color-text);
    background: var(--color-surface-2);
    border-color: var(--color-border);
  }
  textarea {
    min-block-size: calc(var(--size-control) * 5);
    resize: vertical;
    font-family: var(--font-mono);
    font-size: var(--font-size-small);
    line-height: var(--line-height-code);
    padding: var(--space-2);
    color: var(--color-text);
    background: var(--color-bg);
    border: var(--border-width) solid var(--color-border);
    border-radius: var(--radius-md);
  }
  .empty {
    margin: 0;
    color: var(--color-text-muted);
  }
</style>
