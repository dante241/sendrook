<script lang="ts">
  import type { TemplateField, TemplateIssue, VariableContext } from '../../bindings';
  import { classifyToken, leakIssues, leakTitle, tokenTitle, type TemplateState } from '../../cm/variables';
  import { t } from '../../i18n';
  import { editCommands, openContextMenu } from '../../native-menu';
  import { tokenizeTemplate, type TemplateToken } from '../../template-tokens';
  import LeakFix from './LeakFix.svelte';
  import TemplateSuggest from './TemplateSuggest.svelte';
  import VariableCard from './VariableCard.svelte';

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
  // Hovering a token for a moment opens its variable card under it (clicking pins it open); its
  // text (value, hint, problem) is also the token's description. Right-click on selected plain text
  // offers "Add to Environment…", which turns the selection into `{{name}}` through the card.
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

  type Part = {
    text: string;
    start: number;
    end: number;
    state?: TemplateState;
    title?: string;
    token?: TemplateToken;
    issue?: TemplateIssue;
  };

  /** Tokens and leaks of the text in order; a leak overlapping a token (stale context) is dropped. */
  const marked = $derived.by(() => {
    const spans: Part[] = [];
    for (const token of tokenizeTemplate(text)) {
      if (token.kind === 'invalid') continue;
      const state = classifyToken(token, context, field);
      const title = tokenTitle(token, state, context, field);
      spans.push({ text: text.slice(token.start, token.end), start: token.start, end: token.end, state, title, token });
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

  const isProblem = (p: Part) => (p.state === 'undefined' || p.state === 'leak') && !!p.title;
  /** The problems (undefined tokens, plain-text secrets), read as the input's description. */
  const problems = $derived(parts.filter(isProblem));
  /** The other tokens with a text (value, prompt or secret hint), read as their own description. */
  const notes = $derived(parts.filter((p) => p.title && !isProblem(p)));

  const uid = $props.id();
  const descriptionId = `template-overlay-${uid}`;
  const partDescription = (p: Part) => `${descriptionId}-${p.start}`;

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

  // ---------------------------------------------------------------- variable card

  /** How long the pointer rests on a token before its card opens, and may wander off before it closes. */
  const HOVER_MS = 300;
  const LEAVE_MS = 200;

  type Selected = { start: number; end: number; text: string };
  type Card = { left: number; top: number; pinned: boolean } & ({ token: TemplateToken } | { selection: Selected });

  let card = $state<Card | null>(null);
  let cardPop = $state<HTMLElement>();
  let openTimer: ReturnType<typeof setTimeout> | undefined;
  let closeTimer: ReturnType<typeof setTimeout> | undefined;

  /** The viewport point under `el` where a card opens. */
  function under(el: Element): { left: number; top: number } {
    const r = el.getBoundingClientRect();
    return { left: r.left, top: r.bottom };
  }

  function hoverToken(e: PointerEvent, token: TemplateToken) {
    clearTimeout(closeTimer);
    clearTimeout(openTimer);
    if (card && (card.pinned || ('token' in card && card.token.start === token.start))) return;
    const at = under(e.currentTarget as Element);
    openTimer = setTimeout(() => {
      if (!card?.pinned) card = { ...at, token, pinned: false };
    }, HOVER_MS);
  }

  function leaveSoon() {
    clearTimeout(openTimer);
    if (!card || card.pinned) return;
    clearTimeout(closeTimer);
    closeTimer = setTimeout(() => {
      if (card && !card.pinned && !cardPop?.matches(':hover') && !cardPop?.contains(document.activeElement)) card = null;
    }, LEAVE_MS);
  }

  function pinToken(e: MouseEvent, token: TemplateToken) {
    clearTimeout(openTimer);
    clearTimeout(closeTimer);
    card = { ...under(e.currentTarget as Element), token, pinned: true };
  }

  function closeCard() {
    clearTimeout(openTimer);
    clearTimeout(closeTimer);
    card = null;
  }

  // A card closes on Escape (below), on a press outside it and the field, and once its owner unmounts.
  $effect(() => {
    if (!card) return;
    const outside = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (target && (cardPop?.contains(target) || root?.contains(target))) return;
      closeCard();
    };
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  });
  $effect(() => () => {
    clearTimeout(openTimer);
    clearTimeout(closeTimer);
  });

  /** Puts `{{name}}` over the selection the card was opened for; the owner sees it as typing. */
  function replaceSelection(sel: Selected, name: string) {
    const el = input;
    closeCard();
    if (!el || el.value.slice(sel.start, sel.end) !== sel.text) return;
    const token = `{{${name}}}`;
    el.value = el.value.slice(0, sel.start) + token + el.value.slice(sel.end);
    const caret = sel.start + token.length;
    el.focus();
    el.setSelectionRange(caret, caret);
    el.dispatchEvent(new Event('input', { bubbles: true }));
  }

  /**
   * Right-click on selected plain text: "Add to Environment…" beside the system's edit commands
   * (they act on the focused input, a paste replaces the selection); else the webview's own menu.
   */
  function selectionMenu(e: MouseEvent) {
    const el = input;
    if (!el || !context) return;
    const start = el.selectionStart ?? 0;
    const end = el.selectionEnd ?? 0;
    const text = el.value.slice(start, end);
    if (!text.trim() || text.includes('{{')) return;
    const sel = { start, end, text };
    const left = e.clientX;
    void openContextMenu(e, [
      {
        id: 'var-card-add',
        label: t('var-card-menu-add'),
        action: () => {
          clearTimeout(openTimer);
          card = { left, top: el.getBoundingClientRect().bottom, selection: sel, pinned: true };
        },
      },
      { separator: true },
      ...editCommands(),
    ]);
  }

  $effect(() => {
    const el = input;
    if (!el) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && card) closeCard();
    };
    el.addEventListener('contextmenu', selectionMenu);
    el.addEventListener('keydown', onKey);
    return () => {
      el.removeEventListener('contextmenu', selectionMenu);
      el.removeEventListener('keydown', onKey);
    };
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
    if (!el || problems.length === 0) return;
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
          aria-describedby={part.title ? partDescription(part) : undefined}
          onpointerdown={(e) => selectToken(e, part)}
          onpointerenter={part.token ? (e) => hoverToken(e, part.token!) : undefined}
          onpointerleave={part.token ? leaveSoon : undefined}
          onclick={(e) => {
            if (part.issue) fixing = fixing === part.issue ? null : part.issue;
            else if (part.token) pinToken(e, part.token);
          }}>{shown(part)}</span
        >{:else}{part.text}{/if}{/each}</span
  >
  {#if problems.length}
    <span id={descriptionId} class="visually-hidden">
      {#each problems as part (part.start)}
        <span id={partDescription(part)}>{part.title}</span>
      {/each}
    </span>
  {/if}
  {#if notes.length}
    <span class="visually-hidden">
      {#each notes as part (part.start)}
        <span id={partDescription(part)}>{part.title}</span>
      {/each}
    </span>
  {/if}
</span>
<!-- Every templated input (URL bars, header/param/form cells, auth fields) suggests after `{{`. -->
{#if context}<TemplateSuggest input={input ?? undefined} {context} />{/if}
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
{#if card && context}
  {@const open = card}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="var-card-pop"
    bind:this={cardPop}
    onpointerenter={() => clearTimeout(closeTimer)}
    onpointerleave={leaveSoon}
    onfocusin={() => {
      // Working in the card (typing a value) keeps it open like a click on its token.
      if (card) card.pinned = true;
    }}
    onkeydown={(e) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      closeCard();
      input?.focus();
    }}
  >
    {#key 'selection' in open ? open.selection : open.token.start}
      {#if 'selection' in open}
        {@const sel = open.selection}
        <VariableCard
          requestId={context.request_id}
          {context}
          selection={sel.text}
          at={open}
          onreplace={(name) => replaceSelection(sel, name)}
        />
      {:else}
        <VariableCard requestId={context.request_id} {context} {field} token={open.token} at={open} />
      {/if}
    {/key}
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
  /* Holds the card's pointer and key handling; the card places itself (`at`). */
  .var-card-pop {
    display: contents;
  }
  .leak-fix-pop {
    position: absolute;
    inset-block-start: 100%;
    inset-inline-start: 0;
    z-index: var(--z-menu);
    margin-block-start: var(--s05);
  }
</style>
