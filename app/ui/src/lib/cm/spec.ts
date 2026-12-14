// Language support of the API Design editor: YAML or JSON (each loaded on first use), the engine's lint
// (`spec_lint`) as diagnostics, and its problems in the line-number column: the number of a line with a
// warning or an error becomes a marker (`▲ 8`, `● 14`) and the whole line takes the problem's colour.

import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { linter, type Diagnostic } from '@codemirror/lint';
import { RangeSet, RangeSetBuilder, StateEffect, StateField, type EditorState, type Extension, type Text } from '@codemirror/state';
import { Decoration, EditorView, GutterMarker, gutterLineClass, lineNumberMarkers } from '@codemirror/view';
import { tags } from '@lezer/highlight';
import type { SpecLint_Serialize, SpecProblem } from '../bindings';
import { tCode } from '../i18n';
import { errorInfo, ipc } from '../ipc';
import { notify } from '../stores/notify';

export type SpecKind = 'yaml' | 'json';

/** Milliseconds after the last edit before the text is linted. */
export const LINT_DELAY_MS = 300;

export interface SpecEditorOptions {
  /** Called with each lint result of the text on screen. */
  onLint: (lint: SpecLint_Serialize) => void;
  /** Called with the problem of a line marker that was clicked. */
  onSelect: (problem: SpecProblem) => void;
}

/** JSON for a `.json` file, YAML for anything else (`.yaml`, `.yml`). */
export function specKind(path: string): SpecKind {
  return path.toLowerCase().endsWith('.json') ? 'json' : 'yaml';
}

/** The offset of 1-based `line`, `column`, kept inside the document. */
export function offsetOf(doc: Text, line: number, column: number): number {
  const l = doc.line(Math.min(Math.max(line, 1), doc.lines));
  return Math.min(l.from + Math.max(column, 1) - 1, l.to);
}

type Marked = 'error' | 'warning';

const setProblems = StateEffect.define<SpecProblem[]>();

/** The problems of the last lint result, as the engine reported them. */
const problems = StateField.define<SpecProblem[]>({
  create: () => [],
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setProblems)) return e.value;
    return value;
  },
});

class ProblemMarker extends GutterMarker {
  constructor(
    readonly problem: SpecProblem & { severity: Marked },
    readonly onSelect: (problem: SpecProblem) => void,
  ) {
    super();
  }

  override eq(other: ProblemMarker): boolean {
    return other.problem === this.problem;
  }

  override toDOM(): Node {
    const { severity, line } = this.problem;
    const el = document.createElement('span');
    el.className = `cm-spec-marker cm-spec-marker-${severity}`;
    el.dataset.testid = 'spec-gutter-marker';
    el.dataset.severity = severity;
    el.dataset.line = String(line);
    el.textContent = `${severity === 'error' ? '●' : '▲'} ${line}`;
    el.addEventListener('click', () => this.onSelect(this.problem));
    return el;
  }
}

const lineClass = {
  error: new (class extends GutterMarker {
    override elementClass = 'cm-spec-line-error';
  })(),
  warning: new (class extends GutterMarker {
    override elementClass = 'cm-spec-line-warning';
  })(),
};
const lineDeco = {
  error: Decoration.line({ class: 'cm-spec-line-error' }),
  warning: Decoration.line({ class: 'cm-spec-line-warning' }),
};

/** The first problem of each line with an error or a warning (an error wins), by line, in line order. */
function markedLines(state: EditorState): (SpecProblem & { severity: Marked })[] {
  const byLine = new Map<number, SpecProblem & { severity: Marked }>();
  for (const p of state.field(problems)) {
    if (p.severity === 'hint' || p.line > state.doc.lines) continue;
    const seen = byLine.get(p.line);
    if (!seen || (seen.severity === 'warning' && p.severity === 'error')) byLine.set(p.line, p as SpecProblem & { severity: Marked });
  }
  return [...byLine.values()].sort((a, b) => a.line - b.line);
}

function problemDecorations(onSelect: (problem: SpecProblem) => void): Extension {
  return [
    lineNumberMarkers.compute([problems, 'doc'], (state) => {
      const b = new RangeSetBuilder<GutterMarker>();
      for (const p of markedLines(state)) b.add(state.doc.line(p.line).from, state.doc.line(p.line).from, new ProblemMarker(p, onSelect));
      return b.finish();
    }),
    gutterLineClass.compute([problems, 'doc'], (state) =>
      RangeSet.of(markedLines(state).map((p) => lineClass[p.severity].range(state.doc.line(p.line).from))),
    ),
    EditorView.decorations.compute([problems, 'doc'], (state) =>
      Decoration.set(markedLines(state).map((p) => lineDeco[p.severity].range(state.doc.line(p.line).from))),
    ),
  ];
}

function diagnostic(doc: Text, p: SpecProblem): Diagnostic {
  const from = offsetOf(doc, p.line, p.column);
  const to = Math.max(from, offsetOf(doc, p.end_line, p.end_column));
  return { from, to, severity: p.severity, message: tCode(p.code, p.args) };
}

/**
 * The engine's lint of the text, `LINT_DELAY_MS` after the last edit. A request answered after a newer
 * one was sent is dropped, so a slow answer about an older text never replaces the current one.
 */
function specLinter(opts: SpecEditorOptions): Extension {
  let asked = 0;
  return linter(
    async (view) => {
      const id = ++asked;
      const { doc } = view.state;
      let result: SpecLint_Serialize;
      try {
        result = await ipc.call('spec_lint', { text: doc.toString() });
      } catch (e) {
        if (id === asked) notify.error(errorInfo(e));
        return [];
      }
      if (id !== asked || view.state.doc !== doc) return [];
      opts.onLint(result);
      view.dispatch({ effects: setProblems.of(result.problems) });
      return result.problems.map((p) => diagnostic(doc, p));
    },
    { delay: LINT_DELAY_MS },
  );
}

async function language(kind: SpecKind): Promise<Extension> {
  if (kind === 'json') return (await import('@codemirror/lang-json')).json();
  return (await import('@codemirror/lang-yaml')).yaml();
}

/** YAML's plain values (`title: Users API`) are tagged `content`; the artboard colours them as strings. */
const specHighlight = syntaxHighlighting(HighlightStyle.define([{ tag: tags.content, color: 'var(--c-str)' }]));

/**
 * Everything the spec editor adds to `createEditor`: the language of `kind`, the lint and its markers, and the
 * `cm-spec` class the editor theme styles the spec code view by.
 */
export async function specExtensions(kind: SpecKind, opts: SpecEditorOptions): Promise<Extension> {
  return [
    await language(kind),
    specHighlight,
    EditorView.editorAttributes.of({ class: 'cm-spec' }),
    problems,
    specLinter(opts),
    problemDecorations(opts.onSelect),
  ];
}
