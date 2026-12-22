// CLI reference coverage: the subcommand and flag checker in scripts/cli-commands.mjs,
// run on small fixtures and on the built /docs/cli/ pages (en and vi).
// Also checks headings, exit codes, environment variables and reporters on the built pages,
// which come from SITE_DIST (or site/dist).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { CLI_SOURCES, DOCS_PAGES, REPO, SITE, byTag, findAll, page, readRepo, text } from '../acceptance/lib.mjs';

const { cliCommands, missingCommands, cliFlags, missingFlags } = await import(
  pathToFileURL(join(SITE, 'scripts/cli-commands.mjs')).href
);

const MAIN_RS = readRepo('crates/cli/src/main.rs');
const SOURCES = CLI_SOURCES.map(readRepo);
const TODAY = ['init', 'send', 'run', 'load', 'import', 'export', 'mock', 'mcp'];
const CLI_PAGES = ['/docs/cli/', '/vi/docs/cli/'];
const MD = {
  '/docs/cli/': 'site/src/content/docs/docs/cli.md',
  '/vi/docs/cli/': 'site/src/content/docs/vi/docs/cli.md',
};
const withServe = MAIN_RS.replace(/enum Command\s*\{/, (m) => `${m}\n    Serve { port: u16 },`);
const html = (body) => `<!doctype html><html><body><main>${body}</main></body></html>`;
// One documented command the way Starlight renders it: an h2 with the id and a code line.
const section = (c) => `<h2 id="sendrook-${c}">sendrook ${c}</h2><p><code>sendrook ${c} &lt;path&gt;</code></p>`;

// ---------- cliCommands ----------

test('ac08_a_cli_commands_reads_enum_command_in_order', () => {
  assert.deepEqual(cliCommands(MAIN_RS), TODAY);
});

test('ac08_a_cli_commands_counts_braces_and_kebab_cases', () => {
  const src = [
    'struct Cli { #[command(subcommand)] command: Command }',
    'enum Other { Nope }',
    '#[derive(clap::Subcommand)]',
    'enum Command {',
    '    Init {',
    '        dir: PathBuf,',
    '        name: Option<String>,',
    '        nested: Map<String, Vec<(u8, u8)>>,',
    '    },',
    '    FooBar(Args),',
    '    Plain,',
    '    DryRunAll { url: String },',
    '    Serve { port: u16 },',
    '}',
    'enum After { Later }',
  ].join('\n');
  assert.deepEqual(cliCommands(src).sort(), ['dry-run-all', 'foo-bar', 'init', 'plain', 'serve']);
});

test('ac08_a_cli_commands_sees_a_new_struct_variant', () => {
  assert.deepEqual(cliCommands(withServe), ['serve', ...TODAY]);
});

// ---------- missingCommands ----------

test('ac08_c_missing_commands_on_fixture_pages', () => {
  const all = html(['init', 'send', 'serve'].map(section).join(''));
  assert.deepEqual(missingCommands(all, ['init', 'send', 'serve']), []);
  // No id: reported. Code only: reported. Id only: reported.
  const partial = html(
    '<h2 id="sendrook-init">init</h2><p><code>sendrook send file.req.yaml</code></p>' + section('run'),
  );
  assert.deepEqual(new Set(missingCommands(partial, ['send', 'init', 'run', 'mock'])), new Set(['send', 'init', 'mock']));
});

test('ac08_c_missing_commands_on_built_pages', () => {
  for (const p of CLI_PAGES) {
    assert.deepEqual(missingCommands(page(p).html, cliCommands(MAIN_RS)), [], `${p}: real enum`);
    assert.deepEqual(missingCommands(page(p).html, cliCommands(withServe)), ['serve'], `${p}: fake Serve variant`);
  }
});

// ---------- cliFlags ----------

test('ac08_f_cli_flags_from_clap_attributes', () => {
  const src = [
    'struct A {',
    '    #[arg(long = "as", value_name = "ID")]',
    '    format: String,',
    '    #[arg(long, value_name = "PATH")]',
    '    env_file: Option<PathBuf>,',
    '    #[arg(',
    '        long,',
    '        value_enum',
    '    )]',
    '    /// doc comment between the attribute and the field',
    '    pub dry_run: bool,',
    '    #[arg(short = \'o\', value_name = "FILE")]',
    '    output: Option<PathBuf>,',
    '    #[arg(long_help = "not a flag")]',
    '    quiet: bool,',
    '}',
    'fn cmd() { Arg::new("lang").long("lang"); }',
  ].join('\n');
  const flags = cliFlags([src]);
  for (const f of ['--as', '--env-file', '--dry-run', '--lang']) assert.ok(flags.includes(f), `has ${f}`);
  for (const f of ['--format', '--output', '--quiet', '--o']) assert.ok(!flags.includes(f), `no ${f}`);
  assert.equal(new Set(flags).size, flags.length, 'no duplicates');
});

test('ac08_f_cli_flags_from_the_real_sources', () => {
  const flags = cliFlags(SOURCES);
  for (const f of ['--lang', '--var', '--env-file', '--as', '--dry-run', '--workspace', '--timing']) {
    assert.ok(flags.includes(f), `real sources declare ${f}`);
  }
  assert.ok(flags.every((f) => /^--[a-z0-9][a-z0-9-]*$/.test(f)), 'kebab-case long flags');
});

// ---------- missingFlags ----------

test('ac08_f_missing_flags_reports_unknown_flags', () => {
  assert.deepEqual(missingFlags(html('<p><code>sendrook run x --nope</code></p>'), SOURCES), ['--nope']);
  // Order of first appearance, no duplicates, known flags pass.
  const page1 = html(
    '<p><code>sendrook send a.req.yaml --env dev --zeta</code></p>' +
      '<pre><code><div class="ec-line"><span>sendrook run x --alpha --zeta --lang vi</span></div><div class="ec-line">sendrook mock api.yaml --alpha</div></code></pre>',
  );
  assert.deepEqual(missingFlags(page1, SOURCES), ['--zeta', '--alpha']);
});

test('ac08_f_missing_flags_ignores_lines_not_starting_with_sendrook', () => {
  const page1 = html(
    '<pre><code><div class="ec-line">claude mcp add --transport http sendrook http://127.0.0.1:7777</div>' +
      '<div class="ec-line">cargo install --locked sendrook</div></code></pre>' +
      '<pre><code><div class="ec-line">npm test --nope</div><div class="ec-line">sendrook run x --bogus</div></code></pre>' +
      '<p>Pass <code>--nope</code> in prose code.</p>',
  );
  assert.deepEqual(missingFlags(page1, SOURCES), ['--bogus']);
});

test('ac08_f_missing_flags_on_built_docs_pages', () => {
  for (const p of DOCS_PAGES) assert.deepEqual(missingFlags(page(p).html, SOURCES), [], `${p}: every flag exists`);
});

// ---------- built pages ----------

test('ac08_b_each_command_has_its_own_heading_and_code', () => {
  for (const p of CLI_PAGES) {
    const md = readFileSync(join(REPO, MD[p]), 'utf8');
    const front = /^---\r?\n([\s\S]*?)\r?\n---/.exec(md)?.[1] ?? '';
    const order =
      /^sidebar:\s*\{[^}]*\border:\s*(\d+)/m.exec(front)?.[1] ??
      /^sidebar:[ \t]*\r?\n((?:[ \t]+.*\r?\n?)*)/m.exec(front)?.[1].match(/^[ \t]+order:\s*(\d+)/m)?.[1];
    assert.equal(order, '2', `${p}: frontmatter sidebar.order 2`);
    const { doc } = page(p);
    const codes = byTag(doc, 'code').map((c) => text(c).trimStart());
    for (const c of TODAY) {
      assert.match(md, new RegExp(`^## sendrook ${c}\\s*$`, 'm'), `${p}: heading "## sendrook ${c}"`);
      const h = findAll(doc, (e) => e.attrs.id === `sendrook-${c}`);
      assert.ok(h.some((e) => e.tag === 'h2'), `${p}: <h2 id="sendrook-${c}">`);
      const head = `sendrook ${c}`;
      assert.ok(codes.some((t) => t.startsWith(head)), `${p}: code "${head}"`);
    }
  }
});

test('ac08_d_exit_code_table_on_both_pages', () => {
  for (const p of CLI_PAGES) {
    const ok = byTag(page(p).main, 'table').some((t) => {
      const cells = byTag(t, 'td', 'th').map((c) => text(c).trim());
      return ['0', '1', '2', '130'].every((v) => cells.includes(v));
    });
    assert.ok(ok, `${p}: a <table> with cells 0, 1, 2, 130`);
  }
});

test('ac08_e_env_lang_and_reporters_on_both_pages', () => {
  for (const p of CLI_PAGES) {
    for (const w of ['SENDROOK_DATA_DIR', '--lang', 'junit', 'json', 'html']) {
      assert.ok(page(p).mainText.includes(w), `${p}: main has ${w}`);
    }
  }
});
