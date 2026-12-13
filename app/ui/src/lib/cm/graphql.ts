// GraphQL language support of the query editor: syntax, completion and lint from the loaded schema
// (`graphql` + `cm6-graphql`). Both modules load on first use, so only a GraphQL editor pays for them.

import { HighlightStyle, LanguageSupport } from '@codemirror/language';
import { forceLinting, linter, type Diagnostic } from '@codemirror/lint';
import type { Extension } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { styleTags, tags } from '@lezer/highlight';
import type { GraphQLSchema } from 'graphql';
import type { GraphqlSchemaInfo } from '../bindings';

type Graphql = typeof import('graphql');
type Cm6Graphql = typeof import('cm6-graphql');

let modules: Promise<[Graphql, Cm6Graphql]> | null = null;
const load = () => (modules ??= Promise.all([import('graphql'), import('cm6-graphql')]));

/** Schemas built from each loaded introspection result, shared by every editor showing it. */
const built = new WeakMap<GraphqlSchemaInfo, GraphQLSchema>();

function schemaOf(g: Graphql, info: GraphqlSchemaInfo): GraphQLSchema {
  let schema = built.get(info);
  if (!schema) {
    schema = g.buildClientSchema({ __schema: JSON.parse(info.schema_json) });
    built.set(info, schema);
  }
  return schema;
}

/**
 * Syntax errors while no schema is loaded (`cm6-graphql` lints only against a schema): one error at the
 * first place the document stops parsing. A blank document has nothing to mark.
 */
function syntaxLint(g: Graphql, cm: Cm6Graphql): Extension {
  return linter((view): Diagnostic[] => {
    const { doc } = view.state;
    const text = doc.toString();
    if (cm.getSchema(view.state) || !text.trim()) return [];
    try {
      g.parse(text, { noLocation: true });
      return [];
    } catch (e) {
      if (!(e instanceof g.GraphQLError)) throw e;
      const loc = e.locations?.[0];
      const at = loc ? doc.line(Math.min(loc.line, doc.lines)).from + loc.column - 1 : 0;
      // A non-empty range so the mark shows, kept inside the document (an error at its end marks the last character).
      const from = Math.max(0, Math.min(at, doc.length - 1));
      return [{ from, to: from + 1, severity: 'error', message: e.message }];
    }
  });
}

/**
 * Syntax colours of the query editor, as the GraphQL artboard draws them: keywords, `$variables` and type
 * references in their code tokens, operation, field and argument names in the text colour. The query
 * editor takes it instead of the body editors' `syntaxHighlightStyle`.
 */
export const graphqlHighlightStyle: HighlightStyle = HighlightStyle.define([
  { tag: tags.keyword, color: 'var(--c-kw)' },
  { tag: [tags.variableName, tags.number], color: 'var(--c-num)' },
  { tag: tags.typeName, color: 'var(--c-key)' },
  { tag: tags.string, color: 'var(--c-str)' },
  { tag: tags.bool, color: 'var(--c-bool)' },
  { tag: tags.null, color: 'var(--c-null)' },
  { tag: tags.comment, color: 'var(--c-comment)' },
  { tag: tags.punctuation, color: 'var(--c-punct)' },
  { tag: tags.invalid, color: 'var(--c-invalid)' },
]);

/** The GraphQL language, with completion and lint against `info` when a schema is loaded, syntax lint otherwise. */
export async function graphqlExtensions(info?: GraphqlSchemaInfo): Promise<Extension> {
  const [g, cm] = await load();
  // `cm6-graphql` tags every name alike; a type reference (`ID!`, `[Country!]!`) gets its own tag here.
  const language = cm.graphqlLanguage.configure({ props: [styleTags({ 'NamedType/Name NonNullType/"!"': tags.typeName })] });
  return [
    new LanguageSupport(language),
    cm.completion,
    cm.lint,
    cm.jump,
    cm.stateExtensions(info ? schemaOf(g, info) : undefined),
    syntaxLint(g, cm),
  ];
}

/** Swaps the schema of a live editor (`null`: none); the text, selection and history stay. */
export async function setSchema(view: EditorView, info: GraphqlSchemaInfo | null): Promise<void> {
  const [g, cm] = await load();
  cm.updateSchema(view, info ? schemaOf(g, info) : undefined);
  forceLinting(view);
}

export type OperationType = 'query' | 'mutation' | 'subscription';

const OPERATIONS: ReadonlySet<string> = new Set<OperationType>(['query', 'mutation', 'subscription']);

/**
 * The operations of `doc` in order (`name` empty for an anonymous one), read from its tokens so a
 * document being typed, not valid yet, still lists the operations before the first bad character.
 */
export async function operationsOf(doc: string): Promise<{ name: string; type: OperationType }[]> {
  const [g] = await load();
  const { TokenKind: K } = g;
  const lexer = new g.Lexer(new g.Source(doc));
  const found: { name: string; type: OperationType }[] = [];
  let depth = 0;
  // A definition starts at the top level, at the start of the document or after a closed block.
  let atStart = true;
  try {
    for (let tok = lexer.advance(); tok.kind !== K.EOF; tok = lexer.advance()) {
      if (tok.kind === K.BRACE_L || tok.kind === K.PAREN_L || tok.kind === K.BRACKET_L) {
        depth++;
        atStart = false;
      } else if (tok.kind === K.BRACE_R || tok.kind === K.PAREN_R || tok.kind === K.BRACKET_R) {
        depth = Math.max(0, depth - 1);
        atStart = depth === 0 && tok.kind === K.BRACE_R;
      } else {
        if (depth === 0 && atStart && tok.kind === K.NAME && OPERATIONS.has(tok.value)) {
          const next = lexer.lookahead();
          found.push({ name: next.kind === K.NAME ? next.value : '', type: tok.value as OperationType });
        }
        atStart = false;
      }
    }
  } catch {
    // An unterminated string or a stray character ends the scan; what came before still counts.
  }
  return found;
}
