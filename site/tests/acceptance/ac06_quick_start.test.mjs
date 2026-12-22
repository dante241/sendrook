import assert from 'node:assert/strict';
import { test } from 'node:test';
import { DOCS_PAGES, byTag, codeLines, enumCommands, page, readRepo, text } from './lib.mjs';

const PAGES = { '/docs/quick-start/': '/download/', '/vi/docs/quick-start/': '/vi/download/' };

test('ac06_a_quick_start_links_download', () => {
  for (const [p, dl] of Object.entries(PAGES)) {
    assert.ok(byTag(page(p).main, 'a').some((a) => a.attrs.href === dl), `${p}: main links ${dl}`);
  }
});

test('ac06_b_steps_in_order_install_init_send_run', () => {
  for (const p of Object.keys(PAGES)) {
    // Document order of <main>: U+0000 marks where the first download link starts.
    const flow = text(page(p).main, (e) => e.tag === 'a' && /download\/$/.test(e.attrs.href ?? ''));
    const at = [flow.indexOf('\u0000'), flow.indexOf('sendrook init'), flow.indexOf('sendrook send'), flow.indexOf('sendrook run')];
    for (const [i, name] of ['download link', 'sendrook init', 'sendrook send', 'sendrook run'].entries()) {
      assert.ok(at[i] >= 0, `${p}: ${name} present`);
    }
    for (let i = 1; i < at.length; i++) assert.ok(at[i - 1] < at[i], `${p}: steps out of order ${JSON.stringify(at)}`);
  }
});

test('ac06_c_docs_code_uses_real_subcommands', () => {
  const commands = enumCommands(readRepo('crates/cli/src/main.rs'));
  for (const p of DOCS_PAGES) {
    for (const line of codeLines(page(p).doc)) {
      const m = /^sendrook\s+(\S+)/.exec(line.trimStart());
      if (!m || m[1].startsWith('-')) continue;
      assert.ok(commands.includes(m[1]), `${p}: "${line.trim()}" uses unknown subcommand ${m[1]}`);
    }
  }
});
