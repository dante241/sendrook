<script lang="ts">
  import type { TemplateField, TemplateIssue, VariableContext } from '../../bindings';
  import { classifyToken, leakIssues, leakTitle, tokenTitle, type TemplateState } from '../../cm/variables';
  import { tokenizeTemplate } from '../../template-tokens';
  import LeakFix from './LeakFix.svelte';

  // Colours the `{{…}}` tokens of the native input placed right before it, without replacing the
  // input: the overlay sits on top, lets clicks through to the input (except on a token, which
  // selects it) and follows the input's horizontal scroll. Its text box matches the shared control
  // style (border + inline padding); the host gives the box `position: relative` and the input's font.
  // A host whose input has no border or no inline padding takes it off the overlay too.
  // `field` names the request field the text belongs to, so the engine's warnings on it apply. A
  // token is a variable chip (`var`, `bad` when undefined), drawn in the input's own font and
  // without padding so it stays over its text. A plain-text secret the engine found there is
  // marked `leak`; clicking it opens its quick fix below. With `draw` the overlay draws the whole
  // text, as typed, in `--fg` and the host hides the input's own text but keeps its caret, so a
  // token is drawn once instead of over the input's glyphs.
  let {
    value,
    context,
    field = null,
    draw = false,
  }: { value: string; context: VariableContext | null; field?: TemplateField | null; draw?: boolean } = $props();

  /** The input's text while it differs from `value` (typed, not committed yet). */
  let typed = $state<string | null>(null);
  $effect.pre(() => {
    void value;
    typed = null;
  });
  const text = $derived(typed ?? value);

  type Part = { text: string; start: number; end: number; state?: TemplateState; title?: string; issue?: TemplateIssue };

  /** Tokens and leaks of the text in order; a leak overlapping a token (stale context) is dropped. */
  const marked = $derived.by(() => {
    const spans: Part[] = [];
    for (const token of tokenizeTemplate(text)) {
      if (token.kind === 'invalid') continue;
      const state = classifyToken(token, context, field);
      spans.push({ text: text.slice(token.start, token.end), ...token, state, title: tokenTitle(token, state, context, field) });
    }
    // The engine's leak spans are on the committed value.
    for (const issue of typed === null ? leakIssues(context, field) : []) {
      if (issue.end > text.length) continue;
      const { start, end } = issue;
      spans.push({ text: text.slice(start, end), start, end, state: 'leak', title: leakTitle(issue), issue });
    }
    return spans.sort((a, b) => a.start - b.start || (a.state === 'leak' ? 1 : -1));
  });

  const parts = $derived.by(() => {
    const out: Part[] = [];
    let at = 0;
    for (const span of marked) {
      if (span.start < at) continue;
      if (span.start > at) out.push({ text: text.slice(at, span.start), start: at, end: span.start });
      out.push(span);
      at = span.end;
    }
    if (at < text.length) out.push({ text: text.slice(at), start: at, end: text.length });
    return out;
  });

  /** The translated problem texts (undefined tokens, plain-text secrets), read as the input's description. */
  const undefinedTexts = $derived(
    parts.flatMap((p) => ((p.state === 'undefined' || p.state === 'leak') && p.title ? [p.title] : [])),
  );

  const uid = $props.id();
  const descriptionId = `template-overlay-${uid}`;

  /** The leak whose quick fix is open. */
  let fixing = $state<TemplateIssue | null>(null);
  let pop = $state<HTMLElement>();

  // The quick fix closes on Escape (below), on a press outside it and once applied.
  $effect(() => {
    if (!fixing) return;
    const outside = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (target && (pop?.contains(target) || root?.contains(target))) return;
      fixing = null;
    };
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  });

  let root = $state<HTMLElement>();
  let input = $state<HTMLInputElement | null>(null);
  let scroll = $state(0);
  /** The input has focus: a drawn plain-text secret shows whole while it is being edited. */
  let focused = $state(false);

  /** A drawn plain-text secret reads shortened (its start and end) while the field is not being edited. */
  function shown(part: Part): string {
    if (!draw || focused || part.state !== 'leak' || part.text.length <= 16) return part.text;
    return `${part.text.slice(0, 12)}…${part.text.slice(-3)}`;
  }

  $effect(() => {
    const prev = root?.previousElementSibling;
    const el = prev instanceof HTMLInputElement ? prev : null;
    input = el;
  });

  // Follow the input's horizontal scroll (scrolling inputs fire `scroll`; typing and
  // focus changes can move the text without one in some engines).
  $effect(() => {
    const el = input;
    if (!el) return;
    const sync = () => {
      scroll = el.scrollLeft;
      focused = document.activeElement === el;
      if (draw) typed = el.value === value ? null : el.value;
    };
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

<span class="overlay" class:draw data-testid="template-overlay" bind:this={root}>
  <span class="text" aria-hidden="true" style:translate={`${-scroll}px`}
    >{#each parts as part (part.start)}{#if part.state}<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events --><span
          class={['template-token', part.state !== 'leak' && 'var', part.state === 'undefined' && 'bad']}
          data-template-state={part.state}
          title={part.title}
          onpointerdown={(e) => selectToken(e, part)}
          onclick={() => part.issue && (fixing = fixing === part.issue ? null : part.issue)}>{shown(part)}</span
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
{#if fixing && context}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="leak-fix-pop"
    bind:this={pop}
    onkeydown={(e) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      fixing = null;
      input?.focus();
    }}
  >
    <LeakFix requestId={context.request_id} issue={fixing} onapplied={() => (fixing = null)} />
  </div>
{/if}

<style>
  .overlay {
    position: absolute;
    inset: var(--hairline);
    display: flex;
    align-items: center;
    padding-inline: var(--s2);
    overflow: hidden;
    pointer-events: none;
    font: inherit;
    white-space: pre;
    color: transparent;
  }
  .overlay.draw {
    color: var(--fg);
  }
  .text {
    flex: none;
  }
  .template-token {
    padding: 0;
    margin: 0;
    font: inherit;
    pointer-events: auto;
  }
  .leak-fix-pop {
    position: absolute;
    inset-block-start: 100%;
    inset-inline-start: 0;
    z-index: var(--z-menu);
    margin-block-start: var(--s05);
  }
</style>
