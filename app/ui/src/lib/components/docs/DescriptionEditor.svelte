<script lang="ts">
  import { t } from '../../i18n';
  import { errorInfo } from '../../ipc';
  import { isMac } from '../../shortcuts';
  import { notify } from '../../stores/notify';
  import Empty from '../../ui/Empty.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import MarkdownView from './MarkdownView.svelte';

  // Markdown description with Edit / Preview modes. Every keystroke goes to `onchange`; when `onsave` is
  // given, Mod+S in the text area saves (a failure shows an error card and keeps the text and the edit mode).
  // Without `onsave`, Mod+S bubbles to the app's own save shortcut. With `modes` off, the owner shows
  // the Edit / Preview switch and drives `editing`.
  let {
    value,
    onchange,
    onsave,
    editing = $bindable(false),
    modes = true,
  }: {
    value: string;
    onchange: (v: string) => void;
    onsave?: () => Promise<void>;
    editing?: boolean;
    modes?: boolean;
  } = $props();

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
      notify.error(errorInfo(err));
    }
  }
</script>

<section class="editor" data-testid="desc-editor">
  {#if modes}
    <div class="modes">
      <Segmented
        label={t('docs-description-mode')}
        options={[
          { value: 'edit', labelKey: 'docs-description-edit', testid: 'desc-edit' },
          { value: 'preview', labelKey: 'docs-description-preview', testid: 'desc-preview' },
        ]}
        bind:value={() => (editing ? 'edit' : 'preview'), (mode) => (editing = mode === 'edit')}
      />
    </div>
  {/if}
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
    <Empty>{t('docs-description-empty')}</Empty>
  {/if}
</section>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--s15);
  }
  .modes {
    display: flex;
  }
  textarea {
    min-block-size: calc(var(--h-lg) * 5);
    resize: vertical;
    font-family: var(--mono);
    font-size: var(--fs-mono);
    line-height: var(--lh-code);
    padding: var(--s15) var(--s2);
    color: var(--fg);
    background: var(--bg);
    border: var(--hairline) solid var(--sep);
    border-radius: var(--r-sm);
  }
</style>
