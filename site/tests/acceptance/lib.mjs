// Shared helpers of the acceptance suite: dist location, a small HTML parser
// (standard library only), page loading and the CLI facts read from the Rust sources.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

export const REPO = fileURLToPath(new URL('../../../', import.meta.url));
export const SITE = join(REPO, 'site');
export const DIST = process.env.SITE_DIST || join(SITE, 'dist');
export const ORIGIN = 'https://sendrook.dev';
export const GITHUB = 'https://github.com/dante241/sendrook';

export const EN_PAGES = ['/', '/download/', '/docs/', '/docs/quick-start/', '/docs/cli/', '/docs/collection-format/'];
export const VI_PAGES = EN_PAGES.map((p) => '/vi' + p);
export const PAGES = [...EN_PAGES, ...VI_PAGES];
export const DOCS_PAGES = PAGES.filter((p) => p.startsWith('/docs/') || p.startsWith('/vi/docs/'));

export const isVi = (p) => p === '/vi/' || p.startsWith('/vi/');
export const counterpart = (p) => (isVi(p) ? p.slice(3) : '/vi' + p);
export const pageFile = (p) => join(DIST, ...p.split('/').filter(Boolean), 'index.html');

// Every file under `dir`, relative with `/` separators.
export function walk(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((d) => d.isFile())
    .map((d) => join(d.parentPath ?? d.path, d.name).slice(dir.length + 1).split(sep).join('/'))
    .sort();
}

// Every page (an `index.html` of the build), as a URL path.
export function distPages() {
  return walk(DIST)
    .filter((f) => f === 'index.html' || f.endsWith('/index.html'))
    .filter((f) => !f.startsWith('_astro/') && !f.startsWith('pagefind/'))
    .map((f) => '/' + f.slice(0, -'index.html'.length));
}

// ---------- HTML ----------

const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr']);
const RAW = new Set(['script', 'style', 'textarea', 'title']);
const NAMED = {
  amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0', copy: '\u00a9', hellip: '\u2026',
  mdash: '\u2014', ndash: '\u2013', lsquo: '\u2018', rsquo: '\u2019', ldquo: '\u201c', rdquo: '\u201d', middot: '\u00b7',
};

export function decode(s) {
  return s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e) => {
    if (e[0] === '#') {
      const n = e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
      return String.fromCodePoint(n);
    }
    return NAMED[e.toLowerCase()] ?? m;
  });
}

const TOKEN = /<!--[\s\S]*?-->|<![^>]*>|<\/([A-Za-z][\w:-]*)\s*>|<([A-Za-z][\w:-]*)((?:\s+[^\s"'>/=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+))?)*)\s*(\/?)>/g;
const ATTR = /([^\s"'>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;

export function parse(html) {
  const root = { tag: '#root', attrs: {}, children: [], parent: null };
  let cur = root;
  let last = 0;
  TOKEN.lastIndex = 0;
  for (let m; (m = TOKEN.exec(html)); ) {
    if (m.index > last) cur.children.push(decode(html.slice(last, m.index)));
    last = TOKEN.lastIndex;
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
      ATTR.lastIndex = 0;
      for (let a; (a = ATTR.exec(m[3])); ) attrs[a[1].toLowerCase()] = decode(a[2] ?? a[3] ?? a[4] ?? '');
      const el = { tag, attrs, children: [], parent: cur };
      cur.children.push(el);
      if (RAW.has(tag)) {
        const close = html.toLowerCase().indexOf('</' + tag, last);
        const end = close < 0 ? html.length : close;
        const body = html.slice(last, end);
        el.children.push(tag === 'script' || tag === 'style' ? body : decode(body));
        const gt = close < 0 ? html.length : html.indexOf('>', close);
        TOKEN.lastIndex = last = gt < 0 ? html.length : gt + 1;
      } else if (!VOID.has(tag) && !m[4]) {
        cur = el;
      }
    }
  }
  if (last < html.length) cur.children.push(decode(html.slice(last)));
  return root;
}

export function findAll(node, pred, out = []) {
  for (const c of node.children) {
    if (typeof c === 'string') continue;
    if (pred(c)) out.push(c);
    findAll(c, pred, out);
  }
  return out;
}
export const byTag = (node, ...tags) => findAll(node, (e) => tags.includes(e.tag));
export const first = (node, tag) => byTag(node, tag)[0];
export const hasClass = (el, c) => (el.attrs.class ?? '').split(/\s+/).includes(c);
export const inside = (el, tag) => {
  for (let n = el.parent; n; n = n.parent) if (n.tag === tag) return true;
  return false;
};

const NO_TEXT = new Set(['script', 'style', 'template', 'noscript']);

// Text content with tags removed (script/style bodies skipped). Elements matching `mark`
// leave a U+0000 where they start, so document order can be compared on text.
export function text(node, mark) {
  let s = '';
  for (const c of node.children) {
    if (typeof c === 'string') s += c;
    else if (!NO_TEXT.has(c.tag)) s += (mark && mark(c) ? '\u0000' : '') + text(c, mark);
  }
  return s;
}

const cache = new Map();
export function page(p) {
  if (!cache.has(p)) {
    const file = pageFile(p);
    if (!existsSync(file)) throw new Error(`page ${p} missing: ${file} (build the site first)`);
    const html = readFileSync(file, 'utf8');
    const doc = parse(html);
    const main = first(doc, 'main');
    if (!main) throw new Error(`page ${p} has no <main>`);
    cache.set(p, { html, doc, main, mainText: text(main).normalize('NFC') });
  }
  return cache.get(p);
}

// Code lines: every `.ec-line` of a `<pre>`, else the `<pre>` text split on newlines.
export function codeLines(node) {
  const lines = [];
  for (const pre of byTag(node, 'pre')) {
    const ec = findAll(pre, (e) => hasClass(e, 'ec-line'));
    if (ec.length) for (const l of ec) lines.push(text(l));
    else lines.push(...text(pre).split('\n'));
  }
  return lines;
}

// URL -> dist path of an internal reference, or null for external / non-http references.
export function internalPath(ref, fromPage) {
  const v = ref.trim();
  if (!v || /^(mailto|tel|javascript|data|blob):/i.test(v)) return null;
  if (/^\/\//.test(v)) return null;
  if (/^[a-z][a-z0-9+.-]*:/i.test(v) && !v.startsWith(ORIGIN + '/') && v !== ORIGIN) return null;
  const u = new URL(v, ORIGIN + fromPage);
  if (u.origin !== ORIGIN) return null;
  return { pathname: decodeURIComponent(u.pathname), hash: u.hash ? decodeURIComponent(u.hash.slice(1)) : '' };
}

// File in dist that serves `pathname` (`X`, `X/index.html`, `X.html`), or null.
export function resolveFile(pathname) {
  const rel = pathname.replace(/^\/+/, '');
  const candidates = pathname.endsWith('/') ? [join(DIST, rel, 'index.html')] : [join(DIST, rel), join(DIST, rel, 'index.html'), join(DIST, rel + '.html')];
  return candidates.find((f) => existsSync(f) && statSync(f).isFile()) ?? null;
}

export const srcsetUrls = (v) => v.split(',').map((c) => c.trim().split(/\s+/)[0]).filter(Boolean);

// ---------- Rust sources ----------

export const readRepo = (rel) => readFileSync(join(REPO, rel), 'utf8');
const kebab = (s) => s.replace(/([a-z0-9])([A-Z])/g, '$1-$2').replace(/_/g, '-').toLowerCase();

// Variant names of `enum Command { ... }` at brace depth 1, kebab-case.
export function enumCommands(source) {
  const start = source.indexOf('enum Command');
  const open = source.indexOf('{', start);
  const names = [];
  let depth = 1;
  let expectName = true;
  for (let i = open + 1; i < source.length && depth > 0; i++) {
    const ch = source[i];
    if (ch === '{' || ch === '(') depth++;
    else if (ch === '}' || ch === ')') depth--;
    else if (depth === 1 && ch === ',') expectName = true;
    else if (depth === 1 && ch === '#' && source[i + 1] === '[') {
      let d = 0;
      for (; i < source.length; i++) {
        if (source[i] === '[') d++;
        else if (source[i] === ']' && --d === 0) break;
      }
    } else if (depth === 1 && ch === '/' && source[i + 1] === '/') {
      i = source.indexOf('\n', i);
    } else if (depth === 1 && expectName && /[A-Za-z_]/.test(ch)) {
      const m = /^[A-Za-z_]\w*/.exec(source.slice(i));
      names.push(kebab(m[0]));
      i += m[0].length - 1;
      expectName = false;
    }
  }
  return names;
}

export const CLI_SOURCES = ['main', 'run', 'load', 'mock', 'mcp'].map((n) => `crates/cli/src/${n}.rs`);

// Long flags declared with clap derive (`long = "x"` or bare `long` on a field) plus `.long("x")`.
export function clapFlags(sources) {
  const flags = new Set();
  for (const src of sources) {
    const attr = /#\[arg\(([\s\S]*?)\)\]/g;
    for (let m; (m = attr.exec(src)); ) {
      const named = /\blong\s*=\s*"([^"]+)"/.exec(m[1]);
      if (named) flags.add('--' + named[1]);
      else if (/\blong\b(?!\s*=)/.test(m[1])) {
        const rest = src.slice(attr.lastIndex);
        const field = /^(?:\s*(?:#\[[\s\S]*?\]|\/\/[^\n]*))*\s*(?:pub(?:\([^)]*\))?\s+)?(?:r#)?(\w+)\s*:/.exec(rest);
        if (field) flags.add('--' + kebab(field[1]));
      }
    }
    for (const m of src.matchAll(/\.long\("([^"]+)"\)/g)) flags.add('--' + m[1]);
  }
  return flags;
}

// ---------- black-box runs ----------

export function fixture(files) {
  const dir = mkdtempSync(join(tmpdir(), 'sendrook-accept-'));
  for (const [rel, content] of Object.entries(files)) {
    const f = join(dir, rel);
    mkdirSync(dirname(f), { recursive: true });
    writeFileSync(f, content);
  }
  return dir;
}

// Runs `site/scripts/check-dist.mjs` and parses its `<kind> <file>: <message>` lines.
export function checkDist(args) {
  const r = spawnSync(process.execPath, [join(SITE, 'scripts/check-dist.mjs'), ...args], { encoding: 'utf8', timeout: 120_000 });
  const findings = [];
  for (const line of (r.stdout ?? '').split('\n')) {
    const m = /^([a-z][a-z-]*) (\S+?): /.exec(line);
    if (m) findings.push({ kind: m[1], file: m[2] });
  }
  return { status: r.status, stdout: r.stdout, stderr: r.stderr, findings };
}
