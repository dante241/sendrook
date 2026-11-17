// Classifies `{{…}}` spans for highlighting only; interpolation lives in Rust (AR-04).
// Must match `sendrook_template::tokenize` on crates/template/tests/fixtures/tokens.json.
// Offsets are UTF-16 code units (JS string indices).

export type TemplateTokenKind = 'variable' | 'dynamic' | 'env' | 'response' | 'invalid';
export type TemplateToken = { kind: TemplateTokenKind; name: string; start: number; end: number };

const DYNAMIC = /^\$[A-Za-z_][A-Za-z0-9_]*$/;
const ENV_PREFIX = 'process.env.';
const ENV_NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;
const RESPONSE = /^response\(\s*"([^"]+)"\s*(?:,\s*"[^"]*"\s*)?\)/;

function classify(inner: string): { kind: TemplateTokenKind; name: string } {
  if (inner === '') return { kind: 'invalid', name: '' };
  if (inner.startsWith('$')) return { kind: DYNAMIC.test(inner) ? 'dynamic' : 'invalid', name: inner };
  if (inner.startsWith(ENV_PREFIX)) {
    const name = inner.slice(ENV_PREFIX.length);
    return ENV_NAME.test(name) ? { kind: 'env', name } : { kind: 'invalid', name: inner };
  }
  if (inner.startsWith('response(')) {
    const m = RESPONSE.exec(inner);
    return m ? { kind: 'response', name: m[1] } : { kind: 'invalid', name: inner };
  }
  return { kind: 'variable', name: inner };
}

export function tokenizeTemplate(text: string): TemplateToken[] {
  const tokens: TemplateToken[] = [];
  let i = text.indexOf('{{');
  while (i !== -1) {
    // The body runs to the first brace; a `{` there means a later `{{` is the real opener.
    let j = i + 2;
    while (j < text.length && text[j] !== '{' && text[j] !== '}') j++;
    if (j >= text.length) break;
    if (text[j] === '{') {
      i = text.indexOf('{{', j - 1);
      continue;
    }
    if (text[j + 1] === '}') {
      tokens.push({ ...classify(text.slice(i + 2, j).trim()), start: i, end: j + 2 });
      i = text.indexOf('{{', j + 2);
    } else {
      i = text.indexOf('{{', j + 1);
    }
  }
  return tokens;
}
