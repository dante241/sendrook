<script lang="ts">
  import type { TemplateField, VariableContext } from '../../bindings';
  import { classifyToken, tokenTitle } from '../../cm/variables';
  import { tokenizeTemplate } from '../../template-tokens';

  // Colours the `{{…}}` tokens of the native input placed right before it, without replacing the
  // input: the overlay sits on top, lets clicks through to the input (except on a token, which
  // selects it) and follows the input's horizontal scroll. Its text box matches the shared control
  // style (border + inline padding); the host gives the box `position: relative` and the input's font.
  // `field` names the request field the text belongs to, so the engine's warnings on it apply.
  let {
    value,
    context,
    field = null,
  }: { value: string; context: VariableContext | null; field?: TemplateField | null } = $props();

  type Part = { text: string; start: number; end: number; state?: ReturnType<typeof classifyToken>; title?: string };

  const parts = $derived.by(() => {
    const out: Part[] = [];
    let at = 0;
    for (const token of tokenizeTemplate(value)) {
      if (token.kind === 'invalid') continue;
      if (token.start > at) out.push({ text: value.slice(at, token.start), start: at, end: token.start });
      const state = classifyToken(token, context, field);
      out.push({ text: value.slice(token.start, token.end), ...token, state, title: tokenTitle(token, state, context, field) });
      at = token.end;
    }
    if (at < value.length) out.push({ text: value.slice(at), start: at, end: value.length });
    return out;
  });

  /** The translated "not defined" texts (the undefined tokens' titles), read as the input's description. */
  const undefinedTexts = $derived(parts.flatMap((p) => (p.state === 'undefined' && p.title ? [p.title] : [])));

  const uid = $props.id();
  const descriptionId = `template-overlay-${uid}`;

  let root = $state<HTMLElement>();
  let input = $state<HTMLInputElement | null>(null);
  let scroll = $state(0);

  $effect(() => {
    const prev = root?.previousElementSibling;
    input = prev instanceof HTMLInputElement ? prev : null;
  });

  // Follow the input's horizontal scroll (scrolling inputs fire `scroll`; typing and
  // focus changes can move the text without one in some engines).
  $effect(() => {
    const el = input;
    if (!el) return;
    const sync = () => (scroll = el.scrollLeft);
    sync();
    const events = ['scroll', 'input', 'keyup', 'select', 'focus', 'blur'] as const;
    for (const e of events) el.addEventListener(e, sync);
    return () => {
      for (const e of events) el.removeEventListener(e, sync);
    };
  });

  // Assistive tech reads the undefined variables as the input's description, not just their colour.
  $effect(() => {
    const el = input;
    if (!el || undefinedTexts.length === 0) return;
    const ids = (el.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean);
    el.setAttribute('aria-describedby', [...ids, descriptionId].join(' '));
    return () => {
      const rest = (el.getAttribute('aria-describedby') ?? '').split(/\s+/).filter((id) => id && id !== descriptionId);
      if (rest.length) el.setAttribute('aria-describedby', rest.join(' '));
      else el.removeAttribute('aria-describedby');
    };
  });

  function selectToken(e: PointerEvent, part: Part) {
    if (!input) return;
    e.preventDefault();
    input.focus();
    input.setSelectionRange(part.start, part.end);
  }
</script>

<span class="overlay" data-testid="template-overlay" bind:this={root}>
  <span class="text" aria-hidden="true" style:translate={`${-scroll}px`}
    >{#each parts as part (part.start)}{#if part.state}<!-- svelte-ignore a11y_no_static_element_interactions --><span
          class="template-token"
          data-template-state={part.state}
          title={part.title}
          onpointerdown={(e) => selectToken(e, part)}>{part.text}</span
        >{:else}{part.text}{/if}{/each}</span
  >
  {#if undefinedTexts.length}
    <span id={descriptionId} class="visually-hidden">
      {#each undefinedTexts as text, i (i)}
        <span>{text}</span>
      {/each}
    </span>
  {/if}
</span>

<style>
  .overlay {
    position: absolute;
    inset: var(--border-width);
    display: flex;
    align-items: center;
    padding-inline: var(--space-4);
    overflow: hidden;
    pointer-events: none;
    font: inherit;
    white-space: pre;
    color: transparent;
  }
  .text {
    flex: none;
  }
  .template-token {
    pointer-events: auto;
  }
</style>
