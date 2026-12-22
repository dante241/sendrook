import assert from 'node:assert/strict';
import { join } from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';
import {
  CLI_SOURCES, DOCS_PAGES, SITE, byTag, clapFlags, codeLines, enumCommands, findAll, inside, page, readRepo, text,
} from './lib.mjs';

const PAGES = ['/docs/cli/', '/vi/docs/cli/'];
const MAIN_RS = readRepo('crates/cli/src/main.rs');
const cli = () => import(pathToFileURL(join(SITE, 'scripts/cli-commands.mjs')).href);
const withServe = MAIN_RS.replace(/enum Command\s*\{/, (m) => `${m}\n    Serve { port: u16 },`);

test('ac08_a_subcommands_from_enum_command', async () => {
  const own = enumCommands(MAIN_RS);
  for (const c of ['init', 'send', 'run', 'load', 'import', 'export', 'mock', 'mcp']) assert.ok(own.includes(c), `enum Command has ${c}`);
  const { cliCommands } = await cli();
  assert.deepEqual(cliCommands(MAIN_RS), own);
  assert.deepEqual(cliCommands('enum Command {\n  Init { dir: PathBuf, #[arg(long)] name: Option<String> },\n  FooBar(Args),\n}\n'), ['init', 'foo-bar']);
});

test('ac08_b_every_subcommand_documented_in_both_languages', () => {
  for (const p of PAGES) {
    const { doc } = page(p);
    const codes = byTag(doc, 'code').map((c) => text(c).trimStart());
    for (const c of enumCommands(MAIN_RS)) {
      assert.ok(findAll(doc, (e) => e.attrs.id === `sendrook-${c}`).length, `${p}: id="sendrook-${c}"`);
      const head = `sendrook ${c}`;
      assert.ok(codes.some((t) => t === head || (t.startsWith(head) && /\s/.test(t[head.length]))), `${p}: <code> starting "${head}"`);
    }
  }
});

test('ac08_c_missing_commands_reports_new_variant', async () => {
  const { cliCommands, missingCommands } = await cli();
  for (const p of PAGES) {
    assert.deepEqual(missingCommands(page(p).html, cliCommands(withServe)), ['serve'], `${p}: fake Serve variant`);
    assert.deepEqual(missingCommands(page(p).html, cliCommands(MAIN_RS)), [], `${p}: real enum`);
  }
});

test('ac08_d_exit_code_table', () => {
  for (const p of PAGES) {
    const ok = byTag(page(p).main, 'table').some((t) => {
      const cells = byTag(t, 'td', 'th').map((c) => text(c).trim());
      return ['0', '1', '2', '130'].every((v) => cells.includes(v));
    });
    assert.ok(ok, `${p}: a <table> with cells 0, 1, 2, 130`);
  }
});

test('ac08_e_env_lang_and_reporters', () => {
  for (const p of PAGES) {
    for (const w of ['SENDROOK_DATA_DIR', '--lang', 'junit', 'json', 'html']) assert.ok(page(p).mainText.includes(w), `${p}: main has ${w}`);
  }
});

test('ac08_f_every_documented_flag_exists_in_clap', async () => {
  const sources = CLI_SOURCES.map(readRepo);
  const flags = clapFlags(sources);
  for (const f of ['--help', '--version', '--lang']) assert.ok(flags.has(f), `global ${f}`);
  for (const p of DOCS_PAGES) {
    const { doc } = page(p);
    const lines = [
      ...codeLines(doc),
      ...byTag(doc, 'code').filter((c) => !inside(c, 'pre')).map((c) => text(c)),
    ].filter((l) => l.trimStart().startsWith('sendrook '));
    for (const l of lines) {
      for (const [tok] of l.matchAll(/--[A-Za-z0-9][\w-]*/g)) assert.ok(flags.has(tok), `${p}: "${l.trim()}" uses unknown flag ${tok}`);
    }
  }
  const { missingFlags } = await cli();
  const fake = '<!doctype html><html><body><main><p><code>sendrook run x --nope</code></p></main></body></html>';
  assert.deepEqual(missingFlags(fake, sources), ['--nope']);
  for (const p of DOCS_PAGES) assert.deepEqual(missingFlags(page(p).html, sources), [], `${p}: missingFlags`);
});
