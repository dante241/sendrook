// Classifies `{{…}}` spans for highlighting only; interpolation lives in the engine.
// Mirrors `sendrook_template::tokenize` (grammar and kinds); both are checked against
// crates/template/tests/fixtures/tokens.json. Offsets are UTF-16 code units (JS string indices).

export type TemplateTokenKind = 'variable' | 'dynamic' | 'env' | 'response' | 'invalid_response' | 'invalid';
export type TemplateToken = { kind: TemplateTokenKind; name: string; start: number; end: number };

const ENV_PREFIX = 'process.env.';
const U32_MAX = 4294967295;

/** `"text"` at the start of `s` → [text, rest after the closing quote]. */
function quoted(s: string): [string, string] | null {
  const t = s.trimStart();
  if (!t.startsWith('"')) return null;
  const end = t.indexOf('"', 1);
  return end === -1 ? null : [t.slice(1, end), t.slice(end + 1)];
}

/** `name("arg")` → `arg`. */
function callArg(sel: string, name: string): string | null {
  if (!sel.startsWith(`${name}(`)) return null;
  const q = quoted(sel.slice(name.length + 1));
  return q && q[1].trim() === ')' ? q[0] : null;
}

/** The target of `response("<ref>"[, "<resend>"]).<sel>`, or null when it does not parse. */
function responseTarget(inner: string): string | null {
  const q = quoted(inner.slice('response('.length));
  if (!q || q[0] === '') return null;
  const [target] = q;
  let rest = q[1].trimStart();
  if (rest.startsWith(',')) {
    const p = quoted(rest.slice(1));
    if (!p) return null;
    const [policy] = p;
    if (policy !== 'never' && policy !== 'missing') {
      const minutes = policy.startsWith('expired:') ? policy.slice('expired:'.length) : null;
      if (minutes === null || !/^\+?[0-9]+$/.test(minutes) || Number(minutes) > U32_MAX) return null;
    }
    rest = p[1].trimStart();
  }
  if (!rest.startsWith(').')) return null;
  const sel = rest.slice(2);
  if (sel === 'status' || sel === 'body') return target;
  if (sel.startsWith('body.') && sel.length > 'body.'.length) return target;
  if (callArg(sel, 'body') !== null || callArg(sel, 'header') !== null) return target;
  return null;
}

function classify(inner: string): { kind: TemplateTokenKind; name: string } {
  if (inner === '' || inner === '$') return { kind: 'invalid', name: inner };
  if (inner.startsWith('$')) return { kind: 'dynamic', name: inner };
  if (inner.startsWith(ENV_PREFIX)) {
    const name = inner.slice(ENV_PREFIX.length);
    return name ? { kind: 'env', name } : { kind: 'invalid', name: inner };
  }
  if (inner.startsWith('response(')) {
    const target = responseTarget(inner);
    return target === null ? { kind: 'invalid_response', name: inner } : { kind: 'response', name: target };
  }
  return { kind: 'variable', name: inner };
}

/**
 * Splits `text` into template tokens. `{{` without a matching `}}` is plain text; with nested
 * openers the innermost `{{` wins (`{{{{x}}}}` → `{{x}}`); a body holding a brace is no token.
 */
export function tokenizeTemplate(text: string): TemplateToken[] {
  const tokens: TemplateToken[] = [];
  let cursor = 0;
  for (let open = text.indexOf('{{'); open !== -1; open = text.indexOf('{{', cursor)) {
    const close = text.indexOf('}}', open + 2);
    if (close === -1) break;
    cursor = close + 2;
    const start = open + text.slice(open, close).lastIndexOf('{{');
    const inner = text.slice(start + 2, close);
    if (/[{}]/.test(inner)) continue;
    tokens.push({ ...classify(inner.trim()), start, end: cursor });
  }
  return tokens;
}
