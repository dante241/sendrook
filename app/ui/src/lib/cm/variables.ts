// `{{…}}` highlighting, the variable card on hover and completion in CodeMirror, the spans the
// engine flags as plain-text secrets (`secret.plaintext`) with their quick fix, and "Add to
// Environment…" on selected text. Display only: values and warnings come from the engine's
// `vars_context` and nothing is interpolated here.

import type { Completion, CompletionSource } from '@codemirror/autocomplete';
import { EditorState, RangeSetBuilder, StateEffect, StateField, type Extension } from '@codemirror/state';
import {
  Decoration,
  EditorView,
  ViewPlugin,
  showTooltip,
  type DecorationSet,
  type Tooltip,
  type TooltipView,
  type ViewUpdate,
} from '@codemirror/view';
import { mount, unmount, type Component } from 'svelte';
import type { TemplateField, TemplateIssue, VariableContext } from '../bindings';
import LeakFix from '../components/template/LeakFix.svelte';
import VariableCard from '../components/template/VariableCard.svelte';
import { t, tCode } from '../i18n';
import { editCommands, showContextMenu } from '../native-menu';
import { templateSuggestions } from '../template-complete';
import { tokenizeTemplate, type TemplateToken } from '../template-tokens';

/** How a span shows: a token by its kind or problem, or `leak` for a plain-text secret (not a token). */
export type TemplateState = 'defined' | 'undefined' | 'dynamic' | 'env' | 'response' | 'leak';

/** Engine code of a plain-text secret found in a field. */
export const LEAK_CODE = 'secret.plaintext';

function sameField(a: TemplateField, b: TemplateField): boolean {
  if (a.type !== b.type) return false;
  if (a.type === 'auth' && b.type === 'auth') return a.key === b.key;
  if (!('index' in a) || !('index' in b)) return true;
  return a.index === b.index && a.part === b.part;
}

/** How the engine names `token` in a warning. */
function issueName(token: TemplateToken): string {
  return token.kind === 'env' ? `process.env.${token.name}` : token.name;
}

/**
 * Whether `name` can be the subject of a warning on `token`: the token itself or, for a variable,
 * anything its value reaches, since the engine reports nested problems on the token in the field.
 */
function reaches(token: TemplateToken, name: string, ctx: VariableContext): boolean {
  const seen = new Set<string>();
  const pending = [token];
  for (let t = pending.pop(); t; t = pending.pop()) {
    if (issueName(t) === name) return true;
    if (t.kind !== 'variable' || seen.has(t.name)) continue;
    seen.add(t.name);
    const value = ctx.variables.find((v) => v.name === t.name)?.value;
    if (value) pending.push(...tokenizeTemplate(value));
  }
  return false;
}

/**
 * The engine's warning on exactly this token of `field`, if any. The context can be older than the
 * text being typed, so a warning naming something this token does not use belongs to other text.
 */
export function tokenIssue(
  token: TemplateToken,
  ctx: VariableContext | null,
  field: TemplateField | null,
): TemplateIssue | undefined {
  if (!ctx || !field) return undefined;
  return ctx.issues.find((i) => {
    if (i.diagnostic.code === LEAK_CODE) return false;
    if (i.start !== token.start || i.end !== token.end || !sameField(i.field, field)) return false;
    const name = i.diagnostic.args?.name;
    return name === undefined || reaches(token, name, ctx);
  });
}

/**
 * How a token shows. A token the engine warns about (undefined, unknown dynamic, recursion, malformed
 * `response(...)`) is a problem; otherwise the kind decides, and a variable missing from the context
 * is undefined (the only test while the engine has not analysed the text being typed).
 */
export function classifyToken(
  token: TemplateToken,
  ctx: VariableContext | null,
  field: TemplateField | null = null,
): TemplateState {
  if (tokenIssue(token, ctx, field)) return 'undefined';
  switch (token.kind) {
    case 'dynamic':
      return 'dynamic';
    case 'env':
      return 'env';
    case 'response':
      return 'response';
    case 'invalid_response':
      return 'undefined';
    default:
      return ctx?.variables.some((v) => v.name === token.name) ? 'defined' : 'undefined';
  }
}

/**
 * Hover text of a token: the value of a regular variable, a hint for a prompt variable, a "secret"
 * label for a secret one and the translated reason for a problem. Secret and `process.env` values
 * are never shown.
 */
export function tokenTitle(
  token: TemplateToken,
  state: TemplateState,
  ctx: VariableContext | null,
  field: TemplateField | null = null,
): string | undefined {
  if (state === 'undefined') {
    const issue = tokenIssue(token, ctx, field);
    if (issue) return tCode(issue.diagnostic.code, issue.diagnostic.args ?? undefined);
    if (token.kind === 'invalid_response') return tCode('template.invalid_response', { name: token.name });
    return t('template-undefined', { name: token.name });
  }
  if (state !== 'defined') return undefined;
  const v = ctx?.variables.find((x) => x.name === token.name);
  if (!v) return undefined;
  if (v.secret) return t('template-secret-hint', { name: v.name });
  return v.prompt ? t('template-prompt-hint') : (v.value ?? undefined);
}

/** The plain-text secrets the engine found in `field`, in text order. */
export function leakIssues(ctx: VariableContext | null, field: TemplateField | null): TemplateIssue[] {
  if (!ctx || !field) return [];
  return ctx.issues
    .filter((i) => i.diagnostic.code === LEAK_CODE && i.start < i.end && sameField(i.field, field))
    .sort((a, b) => a.start - b.start);
}

/** Hover text of a plain-text secret: the engine's warning, worded by its kind. */
export function leakTitle(issue: TemplateIssue): string {
  return tCode(issue.diagnostic.code, issue.diagnostic.args ?? undefined);
}

const setContext = StateEffect.define<VariableContext | null>();

const contextField = StateField.define<VariableContext | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setContext)) value = e.value;
    return value;
  },
});

/** CodeMirror classes per state; env and response share the dynamic colour. */
const MARK_CLASS: Record<TemplateState, string> = {
  defined: 'cm-template-defined',
  undefined: 'cm-template-undefined',
  dynamic: 'cm-template-dynamic',
  env: 'cm-template-dynamic',
  response: 'cm-template-dynamic',
  leak: 'cm-template-leak',
};

const BODY: TemplateField = { type: 'body' };

function decorations(state: EditorState): DecorationSet {
  const ctx = state.field(contextField);
  const builder = new RangeSetBuilder<Decoration>();
  for (const token of tokenizeTemplate(state.doc.toString())) {
    if (token.kind === 'invalid') continue;
    const s = classifyToken(token, ctx, BODY);
    // What a token holds or lacks shows in its variable card on hover (`cardOnHover`).
    builder.add(
      token.start,
      token.end,
      Decoration.mark({ class: `template-token ${MARK_CLASS[s]}`, attributes: { 'data-template-state': s } }),
    );
  }
  return builder.finish();
}

/** Marks (`.cm-template-leak`) of the plain-text secrets the engine found in the body. */
export function leakDecorations(ctx: VariableContext | null): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>();
  let at = 0;
  for (const issue of leakIssues(ctx, BODY)) {
    if (issue.start < at) continue;
    builder.add(
      issue.start,
      issue.end,
      Decoration.mark({
        class: `template-token ${MARK_CLASS.leak}`,
        attributes: { 'data-template-state': 'leak', title: leakTitle(issue) },
      }),
    );
    at = issue.end;
  }
  return builder.finish();
}

const marks = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = decorations(view.state);
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.startState.field(contextField) !== u.state.field(contextField)) {
        this.decorations = decorations(u.state);
      }
    }
  },
  { decorations: (p) => p.decorations },
);

/** Leak marks that still fit the document (the context can be older than the text being typed). */
const leakMarks = EditorView.decorations.compute(['doc', contextField], (state) => {
  const length = state.doc.length;
  return leakDecorations(state.field(contextField)).update({ filter: (_from, to) => to <= length });
});

// ---------------------------------------------------------------- quick fix

const openFix = StateEffect.define<TemplateIssue | null>();

/** The leak whose quick fix is open; editing the text closes it, as its span may have moved. */
const fixField = StateField.define<TemplateIssue | null>({
  create: () => null,
  update(value, tr) {
    if (tr.docChanged) value = null;
    for (const e of tr.effects) if (e.is(openFix)) value = e.value;
    return value;
  },
  provide: (f) =>
    showTooltip.compute([f, contextField], (state): Tooltip | null => {
      const issue = state.field(f);
      const ctx = state.field(contextField);
      if (!issue || !ctx || issue.end > state.doc.length) return null;
      return {
        pos: issue.start,
        end: issue.end,
        create(view) {
          const dom = document.createElement('div');
          const close = () => view.dispatch({ effects: openFix.of(null) });
          dom.addEventListener('keydown', (e) => {
            if (e.key !== 'Escape') return;
            e.preventDefault();
            close();
            view.focus();
          });
          const fix = mount(LeakFix, { target: dom, props: { requestId: ctx.request_id, issue, onapplied: close } });
          return { dom, destroy: () => void unmount(fix) };
        },
      };
    }),
});

/** The body leak covering document position `pos`. */
function leakAt(state: EditorState, pos: number): TemplateIssue | undefined {
  return leakIssues(state.field(contextField), BODY).find((i) => i.start <= pos && pos < i.end);
}

const fixOnClick = EditorView.domEventHandlers({
  click(e, view) {
    const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
    const mark = e.target instanceof Element ? e.target.closest('.cm-template-leak') : null;
    const issue = pos !== null ? leakAt(view.state, pos) : undefined;
    const target = issue ?? (mark ? leakAt(view.state, view.posAtDOM(mark)) : undefined);
    if (!target) return false;
    view.dispatch({ effects: openFix.of(target) });
    return false;
  },
  keydown(e, view) {
    if (e.key !== 'Escape' || !view.state.field(fixField)) return false;
    view.dispatch({ effects: openFix.of(null) });
    return true;
  },
});

// ---------------------------------------------------------------- variable card

/** A token's card, or the card turning selected text `text` into a variable. */
type Card = { from: number; to: number } & ({ token: TemplateToken } | { text: string });
type OpenCard = { card: Card; pinned: boolean };

/** Opens a card (`pinned`: it stays until Escape, a press outside it or its Save / Add) or closes it. */
const setCard = StateEffect.define<OpenCard | null>();
/** Pins the open card: its token was clicked or the user works in it. */
const pinCard = StateEffect.define<null>();

/** How long the pointer rests on a token before its card opens, and may wander off before it closes. */
const HOVER_MS = 300;
const LEAVE_MS = 200;
const CARD_CLASS = 'cm-var-card';

/**
 * A tooltip view holding `component` with the props `props(ctx)` gives for the editor's context;
 * mounted again when the context changes, so a variable just added or edited shows as it is now.
 */
function cardView<P extends Record<string, unknown>>(
  view: EditorView,
  component: Component<P>,
  props: (ctx: VariableContext) => P,
): TooltipView {
  const dom = document.createElement('div');
  let ctx = view.state.field(contextField);
  let card = ctx ? mount(component, { target: dom, props: props(ctx) }) : null;
  return {
    dom,
    update(u) {
      const next = u.state.field(contextField);
      if (next === ctx) return;
      ctx = next;
      if (card) void unmount(card);
      card = ctx ? mount(component, { target: dom, props: props(ctx) }) : null;
    },
    destroy: () => {
      if (card) void unmount(card);
    },
  };
}

/** The card tooltip per card, so pinning an open card keeps its view (and the focus in it). */
const cardTips = new WeakMap<Card, Tooltip>();

function cardTooltip(card: Card): Tooltip {
  const known = cardTips.get(card);
  if (known) return known;
  const tip: Tooltip = {
    pos: card.from,
    end: card.to,
    above: false,
    create(view) {
      const close = () => view.dispatch({ effects: setCard.of(null) });
      // `{{name}}` replaces the selected text, unless it changed meanwhile.
      const onreplace = (name: string) => {
        if (!('text' in card) || view.state.sliceDoc(card.from, card.to) !== card.text) return close();
        view.dispatch({ changes: { from: card.from, to: card.to, insert: `{{${name}}}` }, effects: setCard.of(null) });
        view.focus();
      };
      const tv = cardView(view, VariableCard, (c) =>
        'token' in card
          ? { requestId: c.request_id, context: c, token: card.token, field: BODY, ondone: close }
          : { requestId: c.request_id, context: c, selection: card.text, onreplace },
      );
      tv.dom.classList.add(CARD_CLASS);
      tv.dom.addEventListener('keydown', (e) => {
        if (e.key !== 'Escape') return;
        e.preventDefault();
        close();
        view.focus();
      });
      tv.dom.addEventListener('focusin', () => {
        if (view.state.field(cardField)?.pinned === false) view.dispatch({ effects: pinCard.of(null) });
      });
      tv.dom.addEventListener('mouseenter', () => view.plugin(cardHover)?.cancelClose());
      tv.dom.addEventListener('mouseleave', () => view.plugin(cardHover)?.closeSoon());
      return tv;
    },
  };
  cardTips.set(card, tip);
  return tip;
}

/** The open card; editing the text closes it, as its span may have moved. */
const cardField = StateField.define<OpenCard | null>({
  create: () => null,
  update(value, tr) {
    if (tr.docChanged) value = null;
    for (const e of tr.effects) {
      if (e.is(setCard)) value = e.value;
      else if (e.is(pinCard) && value) value = { card: value.card, pinned: true };
    }
    return value;
  },
  provide: (f) => showTooltip.compute([f], (state) => {
    const open = state.field(f);
    return open ? cardTooltip(open.card) : null;
  }),
});

/** The `{{token}}` mark (not a leak) `target` is in. */
function tokenMark(target: EventTarget | null): Element | null {
  return target instanceof Element ? target.closest('.template-token:not(.cm-template-leak)') : null;
}

/** The token marked by `mark`. */
function markedToken(view: EditorView, mark: Element): TemplateToken | undefined {
  const pos = view.posAtDOM(mark);
  return tokenizeTemplate(view.state.doc.toString()).find((t) => t.kind !== 'invalid' && t.start <= pos && pos < t.end);
}

/** Opens a token's card after the pointer rests on it, pins it on a click, closes it when left. */
const cardHover = ViewPlugin.fromClass(
  class {
    openTimer: ReturnType<typeof setTimeout> | undefined;
    closeTimer: ReturnType<typeof setTimeout> | undefined;
    constructor(readonly view: EditorView) {
      document.addEventListener('mousedown', this.outside, true);
    }
    /** A press outside the card (and its own token) closes it. */
    outside = (e: MouseEvent) => {
      const open = this.view.state.field(cardField);
      const target = e.target as Node | null;
      if (!open || !target || this.tip()?.contains(target)) return;
      const mark = tokenMark(target);
      if (mark && this.view.contentDOM.contains(mark) && this.view.posAtDOM(mark) === open.card.from) return;
      this.view.dispatch({ effects: setCard.of(null) });
    };
    tip(): HTMLElement | null {
      return this.view.dom.querySelector<HTMLElement>(`.${CARD_CLASS}`);
    }
    over(mark: Element | null) {
      clearTimeout(this.openTimer);
      const open = this.view.state.field(cardField);
      if (!mark) {
        if (open && !open.pinned) this.closeSoon();
        return;
      }
      this.cancelClose();
      const token = markedToken(this.view, mark);
      if (!token || (open && (open.pinned || open.card.from === token.start))) return;
      this.openTimer = setTimeout(() => {
        if (this.view.state.field(cardField)?.pinned) return;
        this.view.dispatch({ effects: setCard.of({ card: { from: token.start, to: token.end, token }, pinned: false }) });
      }, HOVER_MS);
    }
    pin(mark: Element) {
      clearTimeout(this.openTimer);
      const token = markedToken(this.view, mark);
      if (!token) return;
      const open = this.view.state.field(cardField);
      if (open && 'token' in open.card && open.card.from === token.start) {
        if (!open.pinned) this.view.dispatch({ effects: pinCard.of(null) });
        return;
      }
      this.view.dispatch({ effects: setCard.of({ card: { from: token.start, to: token.end, token }, pinned: true }) });
    }
    /** Closes a hover card soon, unless the pointer or the focus is in it by then. */
    closeSoon() {
      clearTimeout(this.openTimer);
      this.cancelClose();
      this.closeTimer = setTimeout(() => {
        const open = this.view.state.field(cardField);
        const tip = this.tip();
        if (!open || open.pinned || tip?.matches(':hover') || tip?.contains(document.activeElement)) return;
        this.view.dispatch({ effects: setCard.of(null) });
      }, LEAVE_MS);
    }
    cancelClose() {
      clearTimeout(this.closeTimer);
    }
    destroy() {
      clearTimeout(this.openTimer);
      clearTimeout(this.closeTimer);
      document.removeEventListener('mousedown', this.outside, true);
    }
  },
  {
    eventHandlers: {
      mousemove(e) {
        this.over(tokenMark(e.target));
      },
      mouseleave() {
        this.closeSoon();
      },
      click(e) {
        const mark = tokenMark(e.target);
        if (mark) this.pin(mark);
      },
      keydown(e, view) {
        if (e.key !== 'Escape' || !view.state.field(cardField)) return false;
        view.dispatch({ effects: setCard.of(null) });
        return true;
      },
    },
  },
);

const addOnMenu = EditorView.domEventHandlers({
  // Selected plain text: "Add to Environment…" beside the system's edit commands; otherwise the webview's own menu.
  contextmenu(e, view) {
    const { from, to } = view.state.selection.main;
    const text = view.state.sliceDoc(from, to);
    if (!view.state.field(contextField) || !text.trim() || text.includes('{{')) return false;
    e.preventDefault();
    void showContextMenu(
      [
        {
          id: 'var-card-add',
          label: t('var-card-menu-add'),
          action: () => view.dispatch({ effects: setCard.of({ card: { from, to, text }, pinned: true }) }),
        },
        { separator: true },
        ...editCommands(),
      ],
      { x: e.clientX, y: e.clientY },
    );
    return true;
  },
});

// ---------------------------------------------------------------- completion

/** Completes the name after an open `{{`, replacing what was typed since it and closing the token. */
export function templateCompletions(ctx: VariableContext | null): CompletionSource {
  return (c) => {
    const line = c.state.doc.lineAt(c.pos);
    const s = templateSuggestions(c.state.sliceDoc(line.from, c.pos), c.state.sliceDoc(c.pos, c.pos + 2), ctx);
    if (!s) return null;
    const options: Completion[] = s.options.map((o) => ({ label: o.label, apply: o.apply, type: o.type, detail: o.detail }));
    return { from: line.from + s.from, to: c.pos, options, validFor: s.validFor };
  };
}

const completionSource: CompletionSource = (c) => templateCompletions(c.state.field(contextField, false) ?? null)(c);

/**
 * Highlighting, the variable card on hover and completion of templates against `ctx`, the
 * plain-text secrets it reports with their quick fix (click the mark) and "Add to Environment…" on
 * selected text; change it with `updateVariableContext`.
 */
export function variableExtensions(ctx: VariableContext | null): Extension[] {
  return [
    contextField.init(() => ctx),
    marks,
    leakMarks,
    fixField,
    fixOnClick,
    cardField,
    cardHover,
    addOnMenu,
    EditorState.languageData.of(() => [{ autocomplete: completionSource }]),
  ];
}

/** Re-marks the editor for `ctx` in place: the document, selection and undo history stay as they are. */
export function updateVariableContext(view: EditorView, ctx: VariableContext | null): void {
  if (view.state.field(contextField, false) === undefined) return;
  view.dispatch({ effects: setContext.of(ctx) });
}
