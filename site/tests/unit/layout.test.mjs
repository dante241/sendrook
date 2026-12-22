// Layout checker: headless Chrome over a served dist, every page x 3 widths x 2 themes.
// Covers page discovery, overlap, cut text, contrast, theme and report output (overlap, cut text and
// contrast also through the self-test page), plus third-party requests seen in the browser.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('../../scripts/layout.mjs', import.meta.url));
const { run } = await import(script);

const TIMEOUT = 180_000;

function page(body, { css = '', lang = 'en' } = {}) {
  return `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Page</title>
<link rel="icon" href="data:,">
<style>
:root { color-scheme: light dark; }
body { margin: 0; padding: 16px; background: #ffffff; color: #111111; font: 16px/1.5 system-ui, sans-serif; }
@media (prefers-color-scheme: dark) { body { background: #111111; color: #eeeeee; } }
${css}
</style>
</head>
<body><main>${body}</main></body>
</html>
`;
}

function makeDist(files) {
  const dir = mkdtempSync(join(tmpdir(), 'layout-dist-'));
  for (const [rel, html] of Object.entries(files)) {
    const path = join(dir, rel);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, html);
  }
  return dir;
}

const CLEAN = {
  'index.html': page('<h1>Sendrook</h1><p>A quiet API client.</p>'),
  'vi/index.html': page('<h1>Sendrook</h1><p>Ứng dụng gọi API gọn nhẹ.</p>', { lang: 'vi' }),
};

function cli(args, env = {}) {
  return spawnSync(process.execPath, [script, ...args], {
    encoding: 'utf8',
    env: { ...process.env, ...env },
    timeout: TIMEOUT,
  });
}

test('ac11_g_self_test_finds_all_five_kinds', { timeout: TIMEOUT }, () => {
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const r = cli(['--self-test', '--out', out]);
  assert.equal(r.status, 0, r.stdout + r.stderr);
  const report = JSON.parse(readFileSync(join(out, 'report.json'), 'utf8'));
  const kinds = new Set(report.findings.map((f) => f.kind));
  for (const k of ['hscroll', 'overlap', 'clip', 'contrast', 'external']) {
    assert.ok(kinds.has(k), `self-test missed ${k}`);
  }
});

test('ac11_g_self_test_missing_kind_exits_1', { timeout: TIMEOUT }, () => {
  const dist = makeDist({
    'index.html': page('<h1>Wide only</h1><div style="width: 600px; height: 10px"></div>'),
  });
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const r = cli(['--self-test', '--dist', dist, '--out', out]);
  assert.equal(r.status, 1, r.stdout + r.stderr);
});

test('ac11_f_clean_two_pages_twelve_combos_no_findings', { timeout: TIMEOUT }, async () => {
  const dist = makeDist(CLEAN);
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const res = await run({ dist, out });
  assert.equal(res.combos, 12);
  assert.deepEqual(res.findings, []);
});

test('ac11_f_cli_clean_writes_reports_and_exits_0', { timeout: TIMEOUT }, () => {
  const dist = makeDist(CLEAN);
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const r = cli(['--dist', dist, '--out', out]);
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.ok(existsSync(join(out, 'REPORT.md')), 'REPORT.md missing');
  const report = JSON.parse(readFileSync(join(out, 'report.json'), 'utf8'));
  assert.equal(report.combos, 12);
  assert.deepEqual(report.findings, []);
});

test('ac11_f_report_md_records_combos_and_zero_findings', { timeout: TIMEOUT }, () => {
  const dist = makeDist(CLEAN);
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const r = cli(['--dist', dist, '--out', out]);
  assert.equal(r.status, 0, r.stdout + r.stderr);
  const numbers = (readFileSync(join(out, 'REPORT.md'), 'utf8').match(/\d+/g) ?? []).map(Number);
  assert.ok(numbers.includes(12), 'REPORT.md lacks the combo count 12');
  assert.ok(numbers.includes(0), 'REPORT.md lacks the finding count 0');
});

test('ac11_a_default_dist_from_site_dist_covers_every_page', { timeout: TIMEOUT }, () => {
  const dist = makeDist({
    ...CLEAN,
    'download/index.html': page('<h1>Download</h1><p>Get it.</p>'),
  });
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const r = cli(['--out', out], { SITE_DIST: dist });
  assert.equal(r.status, 0, r.stdout + r.stderr);
  const report = JSON.parse(readFileSync(join(out, 'report.json'), 'utf8'));
  assert.equal(report.combos, 18);
  assert.deepEqual(report.findings, []);
});

let negatives;
function negativeRun() {
  negatives ??= run({
    dist: makeDist({
      'nested/index.html': page(
        '<div><p>Parent text <span>child text</span></p></div>' +
          '<p class="a">First line</p><p class="b">Second line</p>',
        { css: 'p { margin: 0; line-height: 24px; } .b { margin-top: -1px; }' },
      ),
      'ellipsis/index.html': page(
        '<p class="cut">A very long sentence that does not fit in a narrow box at all</p>',
        { css: '.cut { width: 100px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }' },
      ),
      'code/index.html': page(
        '<h1>Code</h1><pre><a href="#x" class="dim">dim link in pre</a></pre>' +
          '<p>See <code><a href="#y" class="dim">dim link in code</a></code>.</p>',
        { css: '.dim { color: #cccccc; } @media (prefers-color-scheme: dark) { .dim { color: #333333; } }' },
      ),
      'ancestor/index.html': page(
        '<h1>Ancestor</h1><div class="panel"><div><p class="on-dark">Light text on a dark panel</p></div></div>',
        { css: '.panel { background: #111111; padding: 8px; } .on-dark { color: #eeeeee; background: transparent; }' },
      ),
    }),
    out: mkdtempSync(join(tmpdir(), 'layout-out-')),
  });
  return negatives;
}

test('ac11_b_nested_boxes_and_sub_2px_overlap_not_reported', { timeout: TIMEOUT }, async () => {
  const res = await negativeRun();
  assert.deepEqual(res.findings.filter((f) => f.kind === 'overlap'), []);
});

test('ac11_b_text_in_closed_details_not_reported', { timeout: TIMEOUT }, async () => {
  const dist = makeDist({
    'index.html': page(
      '<details class="toc"><summary>On this page</summary><ul><li><a href="#a">Hidden entry over the title</a></li></ul></details>' +
        '<h1>Visible page title</h1>',
      { css: '.toc { position: relative; } .toc ul { position: absolute; top: 24px; left: 0; margin: 0; padding: 0; list-style: none; } h1 { margin: 0; }' },
    ),
  });
  const res = await run({ dist, out: mkdtempSync(join(tmpdir(), 'layout-out-')) });
  assert.deepEqual(res.findings.filter((f) => f.kind === 'overlap'), []);
});

test('ac11_b_text_in_open_details_overlap_reported', { timeout: TIMEOUT }, async () => {
  const dist = makeDist({
    'index.html': page(
      '<details class="toc" open><summary>On this page</summary><ul><li><a href="#a">Shown entry over the title</a></li></ul></details>' +
        '<h1>Visible page title</h1>',
      { css: '.toc { position: relative; } .toc ul { position: absolute; top: 24px; left: 0; margin: 0; padding: 0; list-style: none; } h1 { margin: 0; }' },
    ),
  });
  const res = await run({ dist, out: mkdtempSync(join(tmpdir(), 'layout-out-')) });
  assert.ok(res.findings.some((f) => f.kind === 'overlap'), JSON.stringify(res.findings));
});

test('ac11_c_ellipsis_cut_not_reported', { timeout: TIMEOUT }, async () => {
  const res = await negativeRun();
  assert.deepEqual(res.findings.filter((f) => f.kind === 'clip'), []);
});

test('ac11_d_pre_code_text_not_checked_for_contrast', { timeout: TIMEOUT }, async () => {
  const res = await negativeRun();
  assert.deepEqual(res.findings.filter((f) => f.kind === 'contrast' && f.file === 'code/index.html'), []);
});

test('ac11_d_contrast_uses_nearest_opaque_ancestor_background', { timeout: TIMEOUT }, async () => {
  const res = await negativeRun();
  assert.deepEqual(res.findings.filter((f) => f.kind === 'contrast' && f.file === 'ancestor/index.html'), []);
});

test('ac11_a_hscroll_at_375_only_with_relative_file', { timeout: TIMEOUT }, async () => {
  const dist = makeDist({
    ...CLEAN,
    'wide/index.html': page('<h1>Wide</h1><div class="wide"></div>', {
      css: '.wide { width: 600px; height: 10px; }',
    }),
  });
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const res = await run({ dist, out });
  assert.equal(res.combos, 18);
  const hs = res.findings.filter((f) => f.kind === 'hscroll');
  assert.ok(hs.length > 0, 'expected an hscroll finding');
  for (const f of hs) {
    assert.equal(f.file, 'wide/index.html');
    assert.equal(f.width, 375);
    assert.ok(f.theme === 'light' || f.theme === 'dark');
  }
  assert.deepEqual([...new Set(hs.map((f) => f.theme))].sort(), ['dark', 'light']);
});

test('ac11_f_cli_findings_exit_1', { timeout: TIMEOUT }, () => {
  const dist = makeDist({
    'index.html': page('<h1>Wide</h1><div style="width: 600px; height: 10px"></div>'),
  });
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const r = cli(['--dist', dist, '--out', out]);
  assert.equal(r.status, 1, r.stdout + r.stderr);
  const report = JSON.parse(readFileSync(join(out, 'report.json'), 'utf8'));
  assert.ok(report.findings.some((f) => f.kind === 'hscroll' && f.file === 'index.html'));
});

test('ac11_chrome_missing_exits_2', { timeout: TIMEOUT }, () => {
  const dist = makeDist(CLEAN);
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const r = cli(['--dist', dist, '--out', out], { CHROME_PATH: '/nonexistent' });
  assert.equal(r.status, 2, r.stdout + r.stderr);
});

test('ac09_f_external_request_reported', { timeout: TIMEOUT }, async () => {
  const dist = makeDist({
    'index.html': page('<h1>Img</h1><img src="https://x.test/a.png" alt="" width="10" height="10">'),
  });
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const res = await run({ dist, out });
  const ext = res.findings.filter((f) => f.kind === 'external');
  assert.ok(ext.length > 0, 'expected an external finding');
  for (const f of ext) assert.equal(f.file, 'index.html');
});

test('ac09_f_github_anchor_not_reported', { timeout: TIMEOUT }, async () => {
  const dist = makeDist({
    'index.html': page('<h1>Links</h1><p><a href="https://github.com/dante241/sendrook">GitHub</a></p>'),
  });
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const res = await run({ dist, out });
  assert.deepEqual(res.findings.filter((f) => f.kind === 'external'), []);
});

test('ac11_e_theme_not_applied_in_dark_reported', { timeout: TIMEOUT }, async () => {
  const dist = makeDist({
    'index.html': page('<h1>Light only</h1><p>Always white.</p>', {
      css: '@media (prefers-color-scheme: dark) { body { background: #ffffff; color: #111111; } }',
    }),
  });
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const res = await run({ dist, out });
  const th = res.findings.filter((f) => f.kind === 'theme');
  assert.ok(th.length > 0, 'expected a theme finding');
  for (const f of th) {
    assert.equal(f.file, 'index.html');
    assert.equal(f.theme, 'dark');
  }
});

test('ac11_e_light_background_not_bright_reported', { timeout: TIMEOUT }, async () => {
  const dist = makeDist({
    'index.html': page('<h1>Grey light</h1><p>Mid grey background.</p>', {
      css: '@media (prefers-color-scheme: light) { body { background: #999999; color: #000000; } }',
    }),
  });
  const out = mkdtempSync(join(tmpdir(), 'layout-out-'));
  const res = await run({ dist, out });
  const th = res.findings.filter((f) => f.kind === 'theme');
  assert.ok(th.length > 0, 'expected a theme finding');
  for (const f of th) {
    assert.equal(f.file, 'index.html');
    assert.equal(f.theme, 'light');
  }
});
