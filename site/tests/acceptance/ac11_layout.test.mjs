import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { before, test } from 'node:test';
import { DIST, SITE, distPages } from './lib.mjs';

const LAYOUT = join(SITE, 'scripts/layout.mjs');
const run = (args) => spawnSync(process.execPath, [LAYOUT, ...args], { encoding: 'utf8', timeout: 900_000 });

// One Chrome pass over the real build, shared by every clause below.
let out;
let res;
let report;
before(() => {
  out = mkdtempSync(join(tmpdir(), 'sendrook-layout-'));
  res = run(['--dist', DIST, '--out', out]);
  const json = join(out, 'report.json');
  report = existsSync(json) ? JSON.parse(readFileSync(json, 'utf8')) : null;
});

const log = () => `exit ${res.status}\n${res.stdout}\n${res.stderr}`;
const findings = (kind) => {
  assert.ok(report, `report.json written\n${log()}`);
  return report.findings.filter((f) => f.kind === kind).map((f) => `${f.file} ${f.width} ${f.theme}`);
};

test('ac09_f_browser_requests_stay_on_the_local_origin', () => assert.deepEqual(findings('external'), []));
test('ac11_a_no_horizontal_scroll', () => assert.deepEqual(findings('hscroll'), []));
test('ac11_b_no_overlapping_text', () => assert.deepEqual(findings('overlap'), []));
test('ac11_c_no_clipped_text', () => assert.deepEqual(findings('clip'), []));
test('ac11_d_body_text_contrast', () => assert.deepEqual(findings('contrast'), []));
test('ac11_e_theme_applies_to_body_background', () => assert.deepEqual(findings('theme'), []));

test('ac11_f_report_counts_every_page_width_theme', () => {
  assert.ok(existsSync(join(out, 'REPORT.md')), 'REPORT.md written');
  assert.ok(report, `report.json written\n${log()}`);
  const pages = distPages().length;
  assert.ok(pages > 0, 'dist has pages');
  assert.equal(report.combos, pages * 6, 'combos = pages x 3 widths x 2 themes');
  assert.deepEqual(report.findings, []);
  assert.equal(res.status, 0, log());
});

test('ac11_g_self_test_finds_every_kind', () => {
  const r = run(['--self-test']);
  assert.equal(r.status, 0, `exit ${r.status}\n${r.stdout}\n${r.stderr}`);
});
