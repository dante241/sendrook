// CLI reference coverage: the subcommands and long flags of `crates/cli`, read
// from the Rust sources as text, checked against a built docs page.
// Standard library only.

const kebab = (s) => s.replace(/([a-z0-9])([A-Z])/g, '$1-$2').replace(/_/g, '-').toLowerCase();

// Variant names of `enum Command { ... }`, in declaration order, kebab-case.
// Brace and parenthesis depth is counted so struct and tuple variants keep their
// fields out; attributes and comments at depth 1 are skipped.
export function cliCommands(source) {
  const start = source.search(/\benum\s+Command\s*\{/);
  if (start < 0) return [];
  const names = [];
  let depth = 1;
  let expectName = true;
  for (let i = source.indexOf('{', start) + 1; i < source.length && depth > 0; i++) {
    const ch = source[i];
    if (ch === '/' && source[i + 1] === '/') {
      const end = source.indexOf('\n', i);
      i = end < 0 ? source.length : end;
    } else if (ch === '/' && source[i + 1] === '*') {
      const end = source.indexOf('*/', i + 2);
      i = end < 0 ? source.length : end + 1;
    } else if (ch === '"') {
      for (i++; i < source.length && source[i] !== '"'; i++) if (source[i] === '\\') i++;
    } else if (ch === '{' || ch === '(' || ch === '[') depth++;
    else if (ch === '}' || ch === ')' || ch === ']') depth--;
    else if (depth === 1 && ch === ',') expectName = true;
    else if (depth === 1 && ch === '#') {
      // `#[...]` attribute: skip to its closing bracket.
      const open = source.indexOf('[', i);
      let d = 0;
      for (i = open; i < source.length; i++) {
        if (source[i] === '[') d++;
        else if (source[i] === ']' && --d === 0) break;
      }
    } else if (depth === 1 && expectName && /[A-Za-z_]/.test(ch)) {
      const name = /^[A-Za-z_]\w*/.exec(source.slice(i))[0];
      names.push(kebab(name));
      i += name.length - 1;
      expectName = false;
    }
  }
  return names;
}

// Long flags declared in the clap sources, as `--x`, in order of appearance:
// `#[arg(... long = "x" ...)]`, a bare `#[arg(... long ...)]` on field `foo_bar`
// (`--foo-bar`), and builder `.long("x")` (the global `--help`, `--version`, `--lang`).
export function cliFlags(sources) {
  const flags = new Set();
  for (const src of sources) {
    const attr = /#\[arg\(([\s\S]*?)\)\]/g;
    for (let m; (m = attr.exec(src)); ) {
      const named = /\blong\s*=\s*"([^"]+)"/.exec(m[1]);
      if (named) flags.add('--' + named[1]);
      else if (/\blong\b(?!\s*=)/.test(m[1])) {
        const field = /^(?:\s*(?:#\[[\s\S]*?\]|\/\/[^\n]*))*\s*(?:pub(?:\([^)]*\))?\s+)?(?:r#)?(\w+)\s*:/.exec(
          src.slice(attr.lastIndex),
        );
        if (field) flags.add('--' + kebab(field[1]));
      }
    }
    for (const m of src.matchAll(/\.long\(\s*"([^"]+)"\s*\)/g)) flags.add('--' + m[1]);
  }
  return [...flags];
}

// ---------- HTML ----------

const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'source', 'track', 'wbr']);
const RAW = new Set(['script', 'style', 'textarea', 'title']);
const NAMED = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0' };

const decode = (s) =>
  s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (all, e) => {
    if (e[0] === '#') return String.fromCodePoint(e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : Number(e.slice(1)));
    return NAMED[e.toLowerCase()] ?? all;
  });

// Element tree: { tag, attrs, children, parent }; text nodes are decoded strings.
function parse(html) {
  const root = { tag: '#root', attrs: {}, children: [], parent: null };
  let cur = root;
  const token = /<!--[\s\S]*?-->|<!\[CDATA\[[\s\S]*?\]\]>|<![^>]*>|<\/([a-zA-Z][\w:-]*)\s*>|<([a-zA-Z][\w:-]*)((?:\s+[^\s"'>\/=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+))?)*)\s*(\/?)>/g;
  const attr = /([^\s"'>\/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
  let last = 0;
  for (let m; (m = token.exec(html)); ) {
    if (m.index > last) cur.children.push(decode(html.slice(last, m.index)));
    last = token.lastIndex;
    if (m[1]) {
      const tag = m[1].toLowerCase();
      for (let n = cur; n !== root; n = n.parent) {
        if (n.tag === tag) {
          cur = n.parent;
          break;
        }
      }
    } else if (m[2]) {
      const tag = m[2].toLowerCase();
      const attrs = {};
      for (let a; (a = attr.exec(m[3])); ) attrs[a[1].toLowerCase()] = decode(a[2] ?? a[3] ?? a[4] ?? '');
      const el = { tag, attrs, children: [], parent: cur };
      cur.children.push(el);
      if (RAW.has(tag)) {
        const close = html.toLowerCase().indexOf('</' + tag, last);
        const end = close < 0 ? html.length : close;
        if (tag !== 'script' && tag !== 'style') el.children.push(decode(html.slice(last, end)));
        token.lastIndex = last = end;
      } else if (!VOID.has(tag) && !m[4]) cur = el;
    }
  }
  if (last < html.length) cur.children.push(decode(html.slice(last)));
  return root;
}

function elements(node, out = []) {
  for (const c of node.children) {
    if (typeof c !== 'string') {
      out.push(c);
      elements(c, out);
    }
  }
  return out;
}

const text = (node) => node.children.map((c) => (typeof c === 'string' ? c : text(c))).join('');
const hasClass = (el, name) => (el.attrs.class ?? '').split(/\s+/).includes(name);
const inside = (el, tag) => {
  for (let n = el.parent; n; n = n.parent) if (n.tag === tag) return true;
  return false;
};

// Code lines in document order: each Expressive Code `.ec-line` of a `<pre>` (else the
// `<pre>` text split on newlines), and the text of every `<code>` outside a `<pre>`.
function codeLines(all) {
  const lines = [];
  for (const el of all) {
    if (el.tag === 'pre') {
      const ec = elements(el).filter((e) => hasClass(e, 'ec-line'));
      if (ec.length) for (const l of ec) lines.push(text(l));
      else lines.push(...text(el).split('\n'));
    } else if (el.tag === 'code' && !inside(el, 'pre')) lines.push(text(el));
  }
  return lines;
}

// Commands with no element `id="sendrook-<c>"` or no `<code>` whose text starts with `sendrook <c>`.
export function missingCommands(html, commands) {
  const all = elements(parse(html));
  const ids = new Set(all.map((e) => e.attrs.id).filter(Boolean));
  const codes = all.filter((e) => e.tag === 'code').map((e) => text(e).trimStart());
  return commands.filter((c) => !ids.has(`sendrook-${c}`) || !codes.some((t) => t.startsWith(`sendrook ${c}`)));
}

// `--x` tokens in code lines and inline `<code>` that start with `sendrook ` and are
// not declared in `sources`; order of first appearance, no duplicates.
export function missingFlags(html, sources) {
  const known = new Set(cliFlags(sources));
  const lines = codeLines(elements(parse(html))).filter((l) => l.trimStart().startsWith('sendrook '));
  const missing = new Set();
  for (const l of lines) for (const [tok] of l.matchAll(/--[A-Za-z0-9][\w-]*/g)) if (!known.has(tok)) missing.add(tok);
  return [...missing];
}
