<script lang="ts">
  import { untrack } from 'svelte';
  import type { Scripts } from '../../bindings';
  import { createEditor } from '../../cm';
  import { scriptExtensions } from '../../cm/script';
  import { t } from '../../i18n';
  import PopUp from '../../ui/PopUp.svelte';
  import type { EditorState } from '@codemirror/state';
  import type { EditorView } from '@codemirror/view';

  // Pre-request and post-response scripts of a request, folder or collection: a pop-up picks the block
  // shown in the JavaScript editor. Every edit hands the whole `Scripts` value (both blocks, plus the
  // kept Postman events) to `onchange`; the text is never run or parsed here.
  type Kind = 'pre_request' | 'post_response';

  let {
    scripts,
    onchange,
    kind = $bindable(),
  }: {
    scripts: Scripts;
    onchange: (s: Scripts) => void;
    /** The block shown; unset opens on the first non-empty block, else Pre-request. */
    kind?: Kind;
  } = $props();

  // The panel owns the text while it lives; the owner remounts it to show scripts reloaded from disk.
  // Plain (not reactive) so `onchange` hands out a plain object.
  let current: Scripts = untrack(() => ({ ...scripts }));
  if (untrack(() => kind) === undefined) {
    kind = current.pre_request || !current.post_response ? 'pre_request' : 'post_response';
  }
  const shown = $derived<Kind>(kind ?? 'pre_request');

  const options = $derived<{ value: Kind; label: string }[]>([
    { value: 'pre_request', label: t('scripts-kind-pre') },
    { value: 'post_response', label: t('scripts-kind-post') },
  ]);

  let host = $state<HTMLElement>();
  let view: EditorView | null = null;
  /** Editor state of each block shown so far: switching blocks keeps each one's text, selection and undo. */
  const states = new Map<Kind, EditorState>();

  /** A fresh editor for block `k`; its edits update that block. */
  function editorFor(k: Kind, parent: HTMLElement): EditorView {
    return createEditor({
      parent,
      doc: current[k] ?? '',
      lang: 'javascript',
      onChange: (text) => {
        current = { ...current, [k]: text };
        onchange(current);
      },
      extensions: scriptExtensions(),
    });
  }

  $effect(() => {
    if (!host) return;
    const v = editorFor(untrack(() => shown), host);
    view = v;
    return () => {
      v.destroy();
      view = null;
    };
  });

  // Switching the block swaps the state of the one view.
  let showing: Kind | null = null;
  $effect(() => {
    const k = shown;
    if (!view) return;
    if (showing !== null && showing !== k) {
      states.set(showing, view.state);
      let next = states.get(k);
      if (!next) {
        const detached = editorFor(k, document.createElement('div'));
        next = detached.state;
        detached.destroy();
      }
      view.setState(next);
    }
    showing = k;
  });
</script>

<section class="scripts" data-testid="scripts-panel">
  <div class="bar sub">
    <PopUp
      testid="scripts-kind"
      plain
      size="sm"
      aria-label={t('scripts-kind-label')}
      value={shown}
      {options}
      onchange={(v) => (kind = v)}
    />
    <span class="cap" data-testid="scripts-caption">{t('scripts-caption')}</span>
  </div>
  <div class="code" data-testid="scripts-editor" bind:this={host}></div>
</section>

<style>
  .scripts {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  .cap {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .code {
    flex: 1;
    min-block-size: calc(var(--s8) * 4);
    /* Clip, not hidden: focus in the editor scrolls its own scroller only. */
    overflow: clip;
  }
</style>
