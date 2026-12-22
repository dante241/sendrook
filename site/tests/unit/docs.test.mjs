// Quick start and collection format pages, en and vi: source frontmatter, the built
// pages' step order, real subcommands in code, and the collection format facts read
// at run time from the Rust model and the selftest collection.
// Also checks the download link in each language and the duplicate-name suffix rule.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const siteDir = fileURLToPath(new URL('../../', import.meta.url));
const repoDir = resolve(siteDir, '..');
const distDir = process.env.SITE_DIST || join(siteDir, 'dist');
const docsSrc = join(siteDir, 'src/content/docs');

const readRepo = (rel) => readFileSync(join(repoDir, rel), 'utf8');

const SOURCES = {
  'docs/quick-start.md': { order: 1 },
  'vi/docs/quick-start.md': { order: 1 },
  'docs/collection-format.md': { order: 3 },
  'vi/docs/collection-format.md': { order: 3 },
};
const QUICK_START = { '/docs/quick-start/': '/download/', '/vi/docs/quick-start/': '/vi/download/' };
const FORMAT = ['/docs/collection-format/', '/vi/docs/collection-format/'];
const PAGES = [...Object.keys(QUICK_START), ...FORMAT];

// ---------- source helpers ----------

function source(rel) {
  const file = join(docsSrc, rel);
  assert.ok(existsSync(file), `source ${rel} exists`);
  return readFileSync(file, 'utf8');
}

// Top-level `title`, `description` and `sidebar.order` of a markdown frontmatter.
function frontmatter(md) {
  const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n/.exec(md);
  assert.ok(m, 'frontmatter block present');
  const out = {};
  let inSidebar = false;
  for (const line of m[1].split(/\r?\n/)) {
    const top = /^([A-Za-z_]+):\s*(.*)$/.exec(line);
    if (top) {
      inSidebar = top[1] === 'sidebar';
      out[top[1]] = top[2].replace(/^(['"])(.*)\1$/, '$2').trim();
      continue;
    }
    const nested = /^\s+order:\s*(\d+)\s*$/.exec(line);
    if (inSidebar && nested) out.sidebarOrder = Number(nested[1]);
  }
  return out;
}

// Bodies of fenced code blocks with the given info-string language.
function fences(md, lang) {
  return [...md.matchAll(/^```([^\n`]*)\n([\s\S]*?)^```\s*$/gm)]
    .filter((m) => m[1].trim().split(/\s+/)[0] === lang)
    .map((m) => m[2]);
}

// ---------- built page helpers ----------

const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0' };
function decode(s) {
  return s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e) => {
    if (e[0] === '#') return String.fromCodePoint(e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10));
    return ENTITIES[e.toLowerCase()] ?? m;
  });
}
const stripTags = (html) => decode(html.replace(/<(script|style)\b[\s\S]*?<\/\1>/gi, '').replace(/<[^>]*>/g, ''));

function mainOf(path) {
  const file = join(distDir, ...path.split('/').filter(Boolean), 'index.html');
  assert.ok(existsSync(file), `built page ${path} exists at ${file} (build the site first)`);
  const html = readFileSync(file, 'utf8');
  const open = html.search(/<main\b/i);
  const close = html.toLowerCase().lastIndexOf('</main>');
  assert.ok(open >= 0 && close > open, `${path} has a <main>`);
  return html.slice(open, close);
}
const mainText = (path) => stripTags(mainOf(path)).normalize('NFC');

const EC_LINE = /<div\b[^>]*\bclass\s*=\s*"[^"]*\bec-line\b[^"]*"[^>]*>/gi;

// Code lines of an HTML fragment: each Expressive Code `.ec-line` of a <pre>,
// or the <pre> text split on newlines when it has no `.ec-line`.
function codeLines(html) {
  const lines = [];
  for (const m of html.matchAll(/<pre\b[^>]*>([\s\S]*?)<\/pre>/gi)) {
    const parts = m[1].split(EC_LINE);
    if (parts.length > 1) lines.push(...parts.slice(1).map(stripTags));
    else lines.push(...stripTags(m[1]).split('\n'));
  }
  return lines;
}

const preTexts = (html) => [...html.matchAll(/<pre\b[^>]*>([\s\S]*?)<\/pre>/gi)].map((m) => {
  const parts = m[1].split(EC_LINE);
  return parts.length > 1 ? parts.slice(1).map(stripTags).join('\n') : stripTags(m[1]);
});
const codeTexts = (html) => [...html.matchAll(/<code\b[^>]*>([\s\S]*?)<\/code>/gi)].map((m) => stripTags(m[1]));

// ---------- Rust facts ----------

const kebab = (s) => s.replace(/([a-z0-9])([A-Z])/g, '$1-$2').replace(/_/g, '-').toLowerCase();

// Variant names of `enum Command { ... }` at bracket depth 1, kebab-case.
function cliCommands(src) {
  const start = src.indexOf('enum Command');
  assert.ok(start >= 0, 'enum Command found');
  const names = [];
  let depth = 0;
  let expectName = true;
  for (let i = src.indexOf('{', start); i < src.length; i++) {
    const ch = src[i];
    if (ch === '/' && src[i + 1] === '/') {
      i = src.indexOf('\n', i);
      if (i < 0) break;
    } else if (ch === '{' || ch === '(' || ch === '[') depth++;
    else if (ch === '}' || ch === ')' || ch === ']') {
      if (--depth === 0) break;
    } else if (depth === 1 && ch === ',') expectName = true;
    else if (depth === 1 && ch === '#') continue;
    else if (depth === 1 && expectName && /[A-Za-z_]/.test(ch)) {
      const id = /^[A-Za-z_]\w*/.exec(src.slice(i))[0];
      names.push(kebab(id));
      i += id.length - 1;
      expectName = false;
    }
  }
  return names;
}

// Subcommands used by code lines `sendrook <word>` that are not in `commands`.
function unknownSubcommands(lines, commands) {
  const out = [];
  for (const line of lines) {
    const m = /^sendrook\s+(\S+)/.exec(line.trimStart());
    if (m && !m[1].startsWith('-') && !commands.includes(m[1])) out.push(m[1]);
  }
  return out;
}

function formatVersion() {
  const m = /pub const CURRENT_FORMAT_VERSION: u32 = (\d+);/.exec(readRepo('crates/model/src/lib.rs'));
  assert.ok(m, 'CURRENT_FORMAT_VERSION found in crates/model/src/lib.rs');
  return Number(m[1]);
}

const hasFormatVersionCode = (html, n) => codeTexts(html).some((t) => t.trim() === `format_version: ${n}`);

const SELFTEST_REQ = 'action/selftest/collections/selftest/health.req.yaml';
const squash = (s) => s.replace(/\s+/g, '');

// ---------- source: frontmatter and markdown ----------

test('ac06_frontmatter_title_description_and_sidebar_order', () => {
  for (const [rel, { order }] of Object.entries(SOURCES)) {
    const fm = frontmatter(source(rel));
    assert.ok(fm.title, `${rel}: title`);
    assert.ok(fm.description, `${rel}: description`);
    assert.equal(fm.sidebarOrder, order, `${rel}: sidebar.order`);
  }
});

test('ac07_c_source_yaml_block_is_the_selftest_request_verbatim', () => {
  const want = readRepo(SELFTEST_REQ).replace(/\s+$/, '');
  for (const rel of ['docs/collection-format.md', 'vi/docs/collection-format.md']) {
    const blocks = fences(source(rel), 'yaml').map((b) => b.replace(/\s+$/, ''));
    assert.ok(blocks.includes(want), `${rel}: a \`\`\`yaml block equals ${SELFTEST_REQ}`);
  }
});

// ---------- built pages ----------

test('ac06_a_quick_start_links_download_in_its_language', () => {
  for (const [p, dl] of Object.entries(QUICK_START)) {
    const hrefs = [...mainOf(p).matchAll(/<a\b[^>]*\bhref\s*=\s*"([^"]*)"/gi)].map((m) => decode(m[1]));
    assert.ok(hrefs.includes(dl), `${p}: main links ${dl}`);
  }
});

test('ac06_b_steps_in_order_download_init_send_run', () => {
  for (const [p, dl] of Object.entries(QUICK_START)) {
    const html = mainOf(p);
    const link = new RegExp(`<a\\b[^>]*\\bhref\\s*=\\s*"${dl.replace(/\//g, '\\/')}"[^>]*>`, 'i').exec(html);
    assert.ok(link, `${p}: download link present`);
    // U+0000 marks where the first download link starts, then compare positions on text.
    const flow = stripTags(html.slice(0, link.index) + '\u0000' + html.slice(link.index + link[0].length));
    const at = ['\u0000', 'sendrook init', 'sendrook send', 'sendrook run'].map((s) => flow.indexOf(s));
    for (const [i, name] of ['download link', 'sendrook init', 'sendrook send', 'sendrook run'].entries()) {
      assert.ok(at[i] >= 0, `${p}: ${name} present`);
    }
    for (let i = 1; i < at.length; i++) assert.ok(at[i - 1] < at[i], `${p}: steps out of order ${JSON.stringify(at)}`);
  }
});

test('ac06_c_command_list_parsed_from_enum_command', () => {
  assert.deepEqual(cliCommands(readRepo('crates/cli/src/main.rs')), ['init', 'send', 'run', 'load', 'import', 'export', 'mock', 'mcp']);
  const fake = 'enum Command {\n    /// Start a server.\n    #[command(alias = "s")]\n    Serve { port: u16, #[arg(long)] bind: Option<String> },\n    FooBar(FooArgs),\n}\n';
  assert.deepEqual(cliCommands(fake), ['serve', 'foo-bar']);
});

test('ac06_c_code_lines_use_real_subcommands', () => {
  const commands = cliCommands(readRepo('crates/cli/src/main.rs'));
  // A fake line with an unknown subcommand is caught, options after `sendrook` are skipped.
  const fake = '<pre><code><div class="ec-line"><div class="code"><span>sendrook</span><span> serve</span></div></div><div class="ec-line highlight"><div class="code">sendrook --version</div></div></code></pre>';
  assert.deepEqual(unknownSubcommands(codeLines(fake), commands), ['serve']);
  for (const p of PAGES) {
    assert.deepEqual(unknownSubcommands(codeLines(mainOf(p)), commands), [], `${p}: unknown subcommands in code`);
  }
});

test('ac07_a_names_every_file_of_the_format', () => {
  const names = ['sendrook.yaml', '_collection.yaml', '_folder.yaml', '.req.yaml', 'environments/', '.env.yaml', '.sendrook/local.yaml'];
  for (const p of FORMAT) {
    const t = mainText(p);
    for (const n of names) assert.ok(t.includes(n), `${p}: main has ${n}`);
  }
});

test('ac07_b_format_version_code_matches_the_model_constant', () => {
  const n = formatVersion();
  for (const p of FORMAT) {
    assert.ok(hasFormatVersionCode(mainOf(p), n), `${p}: <code>format_version: ${n}</code>`);
  }
});

test('ac07_c_example_request_is_the_selftest_file', () => {
  const want = squash(readRepo(SELFTEST_REQ));
  for (const p of FORMAT) {
    assert.ok(preTexts(mainOf(p)).some((t) => squash(t) === want), `${p}: a <pre> equals ${SELFTEST_REQ}`);
  }
});

test('ac07_d_duplicate_suffix_and_read_only', () => {
  const en = mainText('/docs/collection-format/');
  assert.ok(en.includes('-2'), 'en main has "-2"');
  assert.ok(en.includes('read-only'), 'en main has "read-only"');
  const vi = mainText('/vi/docs/collection-format/');
  assert.ok(vi.includes('-2'), 'vi main has "-2"');
  assert.ok(vi.includes('chỉ đọc'.normalize('NFC')), 'vi main has "chỉ đọc"');
});
