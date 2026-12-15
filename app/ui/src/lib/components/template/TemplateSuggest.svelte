<script lang="ts">
  // Suggestions after an open `{{` in a native text input (the URL bar): the same list as the body
  // editor, under the input. Focus stays in the input; ↑/↓ move, Enter or Tab inserts, Escape closes.
  // An insert sets the input's value and fires `input` on it, so the owner sees it as typing.
  import type { VariableContext } from '../../bindings';
  import { t } from '../../i18n';
  import { filterSuggestions, templateSuggestions, type TemplateSuggestion } from '../../template-complete';
  import Menu from '../../ui/Menu.svelte';

  let { input, context }: { input: HTMLInputElement | undefined; context: VariableContext | null } = $props();

  /** At most this many rows, so the list stays on screen. */
  const MAX = 12;
  /** A value longer than this is cut with an ellipsis. */
  const HINT_MAX = 40;
  const uid = $props.id();

  let open = $state<{ from: number; to: number; options: TemplateSuggestion[]; left: number; top: number } | null>(null);
  let active = $state(0);
  const items = $derived(
    (open?.options ?? []).map((o, i) => ({
      id: `${uid}-tpl-${i}`,
      label: o.label,
      hint: o.detail && o.detail.length > HINT_MAX ? `${o.detail.slice(0, HINT_MAX - 1)}…` : o.detail,
      testid: 'template-suggest-item',
    })),
  );

  function refresh(el: HTMLInputElement) {
    const caret = el.selectionStart ?? el.value.length;
    const s = el.selectionEnd === caret ? templateSuggestions(el.value.slice(0, caret), el.value.slice(caret, caret + 2), context) : null;
    const options = s ? filterSuggestions(s.options, el.value.slice(s.from, caret)).slice(0, MAX) : [];
    if (!s || options.length === 0) {
      open = null;
      return;
    }
    const r = el.getBoundingClientRect();
    open = { from: s.from, to: caret, options, left: r.left, top: r.bottom };
    active = 0;
  }

  function insert(el: HTMLInputElement, option: TemplateSuggestion) {
    if (!open) return;
    const { from, to } = open;
    el.value = el.value.slice(0, from) + option.apply + el.value.slice(to);
    const caret = from + option.apply.length;
    el.setSelectionRange(caret, caret);
    open = null;
    el.dispatchEvent(new Event('input', { bubbles: true }));
  }

  $effect(() => {
    const el = input;
    if (!el) return;
    const onInput = () => refresh(el);
    const onKeydown = (e: KeyboardEvent) => {
      if (!open) return;
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        active = (active + (e.key === 'ArrowDown' ? 1 : open.options.length - 1)) % open.options.length;
      } else if (e.key === 'Enter' || e.key === 'Tab') {
        e.preventDefault();
        insert(el, open.options[active]);
      } else if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        open = null;
      }
    };
    const close = () => (open = null);
    el.addEventListener('input', onInput);
    el.addEventListener('keydown', onKeydown);
    el.addEventListener('blur', close);
    return () => {
      el.removeEventListener('input', onInput);
      el.removeEventListener('keydown', onKeydown);
      el.removeEventListener('blur', close);
    };
  });

  $effect(() => {
    const id = open ? items[active]?.id : undefined;
    if (id) input?.setAttribute('aria-activedescendant', id);
    else input?.removeAttribute('aria-activedescendant');
    // The list scrolls past its height; the highlighted row stays visible.
    if (id) document.getElementById(id)?.scrollIntoView?.({ block: 'nearest' });
  });
</script>

{#if open && input}
  {@const el = input}
  <div class="suggest" style:left="{open.left}px" style:top="{open.top}px">
    <Menu
      inline
      {items}
      {active}
      label={t('editor-suggestions')}
      testid="template-suggest"
      onpick={(item) => {
        const o = open?.options[items.findIndex((i) => i.id === item.id)];
        if (o) insert(el, o);
      }}
    />
  </div>
{/if}

<style>
  /* Opens under the input, over the content. */
  .suggest {
    position: fixed;
    z-index: var(--z-menu);
    margin-block-start: var(--s05);
  }
</style>
