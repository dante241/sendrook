<script lang="ts">
  // The editor of the open spec: YAML or JSON by its file name, the engine's lint in the line-number
  // column, edits written by the buffer store (`spec-editor.ts`) shortly after typing stops and when it
  // loses focus or unmounts. It registers its flush / undo / redo with the window's store (menu Save,
  // Undo, Redo, a spec switch), moves the cursor to each `reveal`, and shows the on-disk questions
  // and a failed save over the window.
  import { redo, undo } from '@codemirror/commands';
  import { forceLinting } from '@codemirror/lint';
  import { Transaction } from '@codemirror/state';
  import { EditorView } from '@codemirror/view';
  import { onMount, untrack } from 'svelte';
  import { createEditor } from '../../cm';
  import { offsetOf, specExtensions, specKind } from '../../cm/spec';
  import { t, tCode } from '../../i18n';
  import { lint, registerEditor, revealed, selectedProblem } from '../../stores/apidesign';
  import { attachEditor, bufferText, edit, flush, opened, saveError } from '../../stores/spec-editor';
  import Alert from '../../ui/Alert.svelte';
  import ChangedOnDiskBar from './ChangedOnDiskBar.svelte';

  let host: HTMLElement;
  let view = $state<EditorView | null>(null);

  const id = $derived($opened?.id);
  const name = $derived($opened ? ($opened.path.split('/').at(-1) ?? $opened.path) : '');

  // A new editor (language, history) for each newly opened document.
  $effect(() => {
    if (id === undefined) return;
    const path = untrack(() => $opened?.path ?? '');
    let gone = false;
    let made: EditorView | null = null;
    void specExtensions(specKind(path), { onLint: (l) => lint.set(l), onSelect: (p) => selectedProblem.set(p) }).then(
      (extension) => {
        if (gone) return;
        made = createEditor({
          parent: host,
          doc: bufferText(),
          lang: 'text',
          onChange: edit,
          extensions: [extension, EditorView.domEventHandlers({ blur: () => void flush() })],
        });
        view = made;
        forceLinting(made);
      },
    );
    return () => {
      gone = true;
      made?.destroy();
      view = null;
    };
  });

  $effect(() => {
    view?.contentDOM.setAttribute('aria-label', t('apidesign-editor-label', { name }));
  });

  // A reveal asked for before the editor existed (e.g. from the Docs Preview) applies once it does; each is
  // applied once, then cleared.
  $effect(() => {
    const at = $revealed;
    const v = view;
    if (!at || !v) return;
    const pos = offsetOf(v.state.doc, at.line, at.column);
    v.dispatch({ selection: { anchor: pos }, effects: EditorView.scrollIntoView(pos, { y: 'center' }) });
    v.focus();
    revealed.set(null);
  });

  onMount(() => {
    const unregister = registerEditor({
      flush,
      undo: () => void (view && undo(view)),
      redo: () => void (view && redo(view)),
    });
    // The file's text replaces the editor's in place, the cursor kept (cut to the new length); not undoable.
    const detach = attachEditor((text) => {
      if (!view) return;
      const head = Math.min(view.state.selection.main.head, text.length);
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: text },
        selection: { anchor: head },
        annotations: Transaction.addToHistory.of(false),
      });
    });
    return () => {
      unregister();
      detach();
      void flush();
    };
  });
</script>

<div class="spec-editor" data-testid="spec-editor" bind:this={host}></div>

<ChangedOnDiskBar {name} />
{#if $saveError}
  <Alert
    title={t('apidesign-save-failed', { name })}
    titleKey="apidesign-save-failed"
    message={tCode($saveError.code, $saveError.detail ?? {})}
    testid="spec-save-error"
    actions={[{ labelKey: 'apidesign-save-error-ok', variant: 'default', cancel: true, run: () => saveError.set(null) }]}
    onclose={() => saveError.set(null)}
  />
{/if}

<style>
  .spec-editor {
    flex: 1;
    min-block-size: 0;
    display: flex;
    flex-direction: column;
  }
  .spec-editor :global(.cm-editor) {
    flex: 1;
    min-block-size: 0;
  }
</style>
