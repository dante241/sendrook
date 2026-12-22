// Dist checker: every kind runs on a small fake dist built in a temp dir, so it works before the real site exists.
import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('../../scripts/check-dist.mjs', import.meta.url));
const { checkDist } = await import(script);

const temps = [];
after(() => {
  for (const d of temps) rmSync(d, { recursive: true, force: true });
});

function tempDir() {
  const d = mkdtempSync(join(tmpdir(), 'check-dist-'));
  temps.push(d);
  return d;
}

function writeTree(root, files) {
  for (const [rel, content] of Object.entries(files)) {
    if (content === null) {
      rmSync(join(root, rel), { force: true });
      continue;
    }
    mkdirSync(dirname(join(root, rel)), { recursive: true });
    writeFileSync(join(root, rel), content);
  }
}

// One page of the fake site. `path` is the page URL path (`/`, `/download/`, `/vi/docs/cli/`).
// `h1Outside` puts the heading in the header so a test can compare main text alone.
function page({ lang, path, title, h1, body, head = '', switcher = true, h1Outside = false }) {
  const enPath = path.replace(/^\/vi\//, '/');
  const viPath = enPath === '/' ? '/vi/' : `/vi${enPath}`;
  const other = lang === 'vi' ? 'en' : 'vi';
  const pairPath = lang === 'vi' ? enPath : viPath;
  const home = lang === 'vi' ? '/vi/' : '/';
  return `<!doctype html>
<html lang="${lang}" dir="ltr">
<head>
<meta charset="utf-8">
<title>${title}</title>
<link rel="canonical" href="https://sendrook.dev${path}">
<link rel="alternate" hreflang="en" href="https://sendrook.dev${enPath}">
<link rel="alternate" hreflang="vi" href="https://sendrook.dev${viPath}">
<link rel="stylesheet" href="/_astro/app.css">
<script type="module" src="/_astro/app.js"></script>
${head}
</head>
<body>
<header><a href="${home}">Sendrook</a>${switcher ? `<a hreflang="${other}" href="${pairPath}">${other.toUpperCase()}</a>` : ''}${h1Outside ? `<h1 id="top">${h1}</h1>` : ''}</header>
<main>${h1Outside ? '' : `<h1 id="top">${h1}</h1>`}${body}</main>
<footer><a href="https://github.com/dante241/sendrook">GitHub</a> <a href="mailto:hi@sendrook.dev">Mail</a></footer>
</body>
</html>
`;
}

const EN = {
  '/': {
    title: 'Sendrook | API client',
    h1: 'An API client for your desktop',
    body: `<p>Send requests, run collections and load tests offline.</p>
<p><a href="/download/">Download</a> <a href="/docs/cli/#sendrook-run">CLI</a> <a href="#features">Features</a></p>
<picture><source media="(prefers-color-scheme: dark)" srcset="/_astro/hero-dark.png 1x"><img src="/_astro/hero.png" alt="App" width="10" height="10" loading="eager"></picture>
<ul id="features"><li>Collections</li></ul>`,
  },
  '/download/': {
    title: 'Download | Sendrook',
    h1: 'Download Sendrook',
    body: `<p>Get the app from GitHub Releases or Homebrew.</p>
<p><a href="/">Home</a> <a href="https://sendrook.dev/docs/cli/">CLI docs</a> <a href="/docs/cli/?tab=1#sendrook-run">Run</a></p>`,
  },
  '/docs/cli/': {
    title: 'CLI | Sendrook',
    h1: 'Command line',
    body: `<h2 id="sendrook-run">sendrook run</h2><p>Runs a collection from the terminal.</p>
<p><a href="../../download/">Download</a> <a href="#sendrook-run">Here</a> <a href="/download">No slash</a></p>`,
  },
};

const VI = {
  '/vi/': {
    title: 'Sendrook | Ứng dụng gọi API',
    h1: 'Ứng dụng gọi API trên máy của bạn',
    body: `<p>Gửi request, chạy collection và kiểm tải ngay trên máy, không cần mạng.</p>
<p><a href="/vi/download/">Tải về</a> <a href="/vi/docs/cli/#sendrook-run">CLI</a> <a href="#features">Tính năng</a></p>
<picture><source media="(prefers-color-scheme: dark)" srcset="/_astro/hero-dark.png 1x"><img src="/_astro/hero.png" alt="Ứng dụng" width="10" height="10" loading="eager"></picture>
<ul id="features"><li>Bộ sưu tập</li></ul>`,
  },
  '/vi/download/': {
    title: 'Tải về | Sendrook',
    h1: 'Tải Sendrook về máy',
    body: `<p>Tải ứng dụng từ GitHub Releases hoặc Homebrew.</p>
<p><a href="/vi/">Trang chủ</a> <a href="https://sendrook.dev/vi/docs/cli/">Tài liệu CLI</a></p>`,
  },
  '/vi/docs/cli/': {
    title: 'Dòng lệnh | Sendrook',
    h1: 'Dòng lệnh',
    body: `<h2 id="sendrook-run">sendrook run</h2><p>Chạy một bộ sưu tập từ cửa sổ dòng lệnh.</p>
<p><a href="/vi/download/">Tải về</a> <a href="#sendrook-run">Tại đây</a></p>`,
  },
};

function fileOf(path) {
  return `${path.slice(1)}index.html`;
}

function render(path, patch = {}) {
  const lang = path.startsWith('/vi/') ? 'vi' : 'en';
  const spec = (lang === 'vi' ? VI : EN)[path];
  return page({ lang, path, ...spec, ...patch });
}

function baseFiles() {
  const files = {};
  for (const path of [...Object.keys(EN), ...Object.keys(VI)]) files[fileOf(path)] = render(path);
  files['404.html'] =
    '<!doctype html>\n<html lang="en"><head><meta charset="utf-8"><title>Not found | Sendrook</title><link rel="stylesheet" href="/_astro/app.css"></head>\n<body><main><h1>Page not found</h1><p><a href="/">Home</a></p></main></body></html>\n';
  files['_astro/app.css'] = 'body{margin:0;background:url(data:image/png;base64,AAAA)}.x{margin-inline-start:4px}\n';
  files['_astro/app.js'] = 'console.log(1);\n';
  files['_astro/hero.png'] = Buffer.from([0x89, 0x50, 0x4e, 0x47]);
  files['_astro/hero-dark.png'] = Buffer.from([0x89, 0x50, 0x4e, 0x47]);
  files['favicon.svg'] = '<svg xmlns="http://www.w3.org/2000/svg"></svg>\n';
  return files;
}

// Fake dist = clean baseline + overrides (`null` deletes a file).
function makeDist(overrides = {}) {
  const dir = tempDir();
  writeTree(dir, { ...baseFiles(), ...overrides });
  return dir;
}

function baseSrc() {
  return {
    'styles/site.css': '.a{margin-inline-start:4px;padding-inline-end:2px;text-align:start;inset-inline-start:0}\n',
    'components/Home.astro':
      '---\nconst lang = "vi";\n---\n<p class="margin-left">Xin chào – en dash</p>\n<style>.h{padding-inline:2px;float:inline-start}</style>\n',
    'content/docs/index.md': '# Start\n\nHello – en dash is fine.\n',
  };
}

function makeSrc(overrides = {}) {
  const dir = tempDir();
  writeTree(dir, { ...baseSrc(), ...overrides });
  return dir;
}

function has(findings, kind, file) {
  return findings.some((f) => f.kind === kind && f.file === file);
}

function ofKind(findings, kind) {
  return findings.filter((f) => f.kind === kind);
}

function show(findings) {
  return JSON.stringify(findings.map(({ kind, file }) => ({ kind, file })));
}

const ALL = ['links', 'external', 'parity', 'locale-links', 'weight', 'fonts', 'emdash', 'logical-css'];

// ---------- clean baseline ----------

test('ac10_clean_fixture_has_no_findings_for_any_kind', () => {
  const findings = checkDist({ dist: makeDist(), src: makeSrc() });
  assert.deepEqual(findings, [], show(findings));
  const explicit = checkDist({ dist: makeDist(), src: makeSrc(), only: ALL });
  assert.deepEqual(explicit, [], show(explicit));
});

test('ac10_findings_have_kind_file_message_with_dist_relative_slash_paths', () => {
  const dist = makeDist({ 'vi/download/index.html': render('/vi/download/', { body: '<p>Tải về <a href="/vi/nope/">x</a></p>' }) });
  const findings = checkDist({ dist, only: ['links'] });
  assert.equal(findings.length, 1, show(findings));
  const [f] = findings;
  assert.equal(f.kind, 'links');
  assert.equal(f.file, 'vi/download/index.html');
  assert.equal(typeof f.message, 'string');
});

test('ac10_only_restricts_to_the_named_kinds', () => {
  const dist = makeDist({
    '_astro/x.woff2': 'font',
    'download/index.html': render('/download/', { body: '<p><a href="/nope/">x</a></p>' }),
  });
  const fontsOnly = checkDist({ dist, only: ['fonts'] });
  assert.deepEqual(
    fontsOnly.map((f) => f.kind),
    ['fonts'],
    show(fontsOnly),
  );
  const linksOnly = checkDist({ dist, only: ['links'] });
  assert.ok(linksOnly.length > 0 && linksOnly.every((f) => f.kind === 'links'), show(linksOnly));
});

// ---------- links (AC-10) ----------

test('ac10_missing_page_is_reported_as_links', () => {
  const dist = makeDist({
    'download/index.html': render('/download/', { body: '<p>Get it.</p><a href="/nope/">x</a>' }),
  });
  const findings = checkDist({ dist, only: ['links'] });
  assert.ok(has(findings, 'links', 'download/index.html'), show(findings));
});

test('ac10_missing_id_on_existing_target_page_is_reported_as_links', () => {
  const dist = makeDist({
    'download/index.html': render('/download/', { body: '<p>Get it.</p><a href="/docs/cli/#sendrook-zzz">x</a>' }),
  });
  const findings = checkDist({ dist, only: ['links'] });
  assert.ok(has(findings, 'links', 'download/index.html'), show(findings));
});

test('ac10_missing_same_page_id_is_reported_as_links', () => {
  const dist = makeDist({
    'docs/cli/index.html': render('/docs/cli/', { body: '<h2 id="sendrook-run">run</h2><a href="#sendrook-nope">x</a>' }),
  });
  const findings = checkDist({ dist, only: ['links'] });
  assert.ok(has(findings, 'links', 'docs/cli/index.html'), show(findings));
});

test('ac10_missing_src_srcset_and_absolute_site_url_are_reported_as_links', () => {
  const cases = {
    img: '<img src="/_astro/missing.png" alt="">',
    srcset: '<picture><source srcset="/_astro/hero.png 1x, /_astro/gone.png 2x"><img src="/_astro/hero.png" alt=""></picture>',
    script: '<script src="/_astro/gone.js"></script>',
    stylesheet: '<link rel="stylesheet" href="/_astro/gone.css">',
    siteUrl: '<a href="https://sendrook.dev/missing/">x</a>',
    relative: '<a href="../nope/">x</a>',
  };
  for (const [name, html] of Object.entries(cases)) {
    const dist = makeDist({ 'download/index.html': render('/download/', { body: `<p>Get it.</p>${html}` }) });
    const findings = checkDist({ dist, only: ['links'] });
    assert.ok(has(findings, 'links', 'download/index.html'), `${name}: ${show(findings)}`);
  }
});

test('ac10_existing_targets_ids_query_mailto_and_external_links_are_not_reported', () => {
  const dist = makeDist({
    'download/index.html': render('/download/', {
      body: `<p>Get it.</p>
<a href="/docs/cli/#sendrook-run">id</a>
<a href="/docs/cli/?x=1#sendrook-run">query</a>
<a href="/download">no slash</a>
<a href="/favicon.svg">file</a>
<a href="/page.html">html</a>
<a href="/page">html without ext</a>
<a href="https://sendrook.dev/vi/download/">site url</a>
<a href="mailto:hi@sendrook.dev">mail</a>
<a href="https://github.com/dante241/sendrook">gh</a>
<a href="#top">top</a>
<img srcset="/_astro/hero.png 1x, /_astro/hero-dark.png 2x" src="/_astro/hero.png" alt="">`,
    }),
    'page.html': '<!doctype html><html lang="en"><body><main><h1>x</h1></main></body></html>',
  });
  const findings = checkDist({ dist, only: ['links'] });
  assert.deepEqual(findings, [], show(findings));
});

// ---------- external (AC-09) ----------

test('ac09_external_script_src_is_reported', () => {
  const dist = makeDist({ 'download/index.html': render('/download/', { head: '<script src="https://x.test/a.js"></script>' }) });
  const findings = checkDist({ dist, only: ['external'] });
  assert.ok(has(findings, 'external', 'download/index.html'), show(findings));
});

test('ac09_external_request_attributes_are_reported', () => {
  const cases = {
    protocolRelativeStylesheet: '<link rel="stylesheet" href="//cdn.example/a.css">',
    preconnect: '<link rel="preconnect" href="https://x.test">',
    icon: '<link rel="icon" href="http://x.test/favicon.ico">',
    imgSrcset: '<img src="/_astro/hero.png" srcset="https://x.test/a.png 2x" alt="">',
    sourceSrcset: '<picture><source srcset="https://x.test/a.png"><img src="/_astro/hero.png" alt=""></picture>',
    iframe: '<iframe src="https://x.test/embed"></iframe>',
    videoPoster: '<video src="/_astro/v.mp4" poster="https://x.test/p.png"></video>',
    audio: '<audio src="https://x.test/a.mp3"></audio>',
    object: '<object data="https://x.test/o.swf"></object>',
    embed: '<embed src="//x.test/e">',
    inlineStyleUrl: '<style>.a{background:url("https://x.test/bg.png")}</style>',
    inlineStyleImport: '<style>@import "https://x.test/a.css";</style>',
  };
  for (const [name, html] of Object.entries(cases)) {
    const dist = makeDist({ 'download/index.html': render('/download/', { body: `<p>Get it.</p>${html}` }) });
    const findings = checkDist({ dist, only: ['external'] });
    assert.ok(has(findings, 'external', 'download/index.html'), `${name}: ${show(findings)}`);
  }
});

test('ac09_external_url_in_dist_css_is_reported', () => {
  for (const css of ['.a{background:url(https://x.test/bg.png)}', "@import url('//x.test/a.css');", '@import "http://x.test/a.css";']) {
    const dist = makeDist({ '_astro/app.css': css });
    const findings = checkDist({ dist, only: ['external'] });
    assert.ok(has(findings, 'external', '_astro/app.css'), `${css}: ${show(findings)}`);
  }
});

test('ac09_tracker_and_cdn_strings_in_any_file_are_reported', () => {
  for (const needle of ['GoogleTagManager', 'gtag(', 'plausible', 'fonts.gstatic', 'cdn.jsdelivr', 'unpkg.com', 'clarity.ms']) {
    const dist = makeDist({ '_astro/app.js': `const u = "${needle}";\n` });
    const findings = checkDist({ dist, only: ['external'] });
    assert.ok(has(findings, 'external', '_astro/app.js'), `${needle}: ${show(findings)}`);
  }
});

test('ac09_plain_external_links_and_site_alternates_are_not_reported', () => {
  const dist = makeDist({
    'download/index.html': render('/download/', {
      head: '<link rel="sitemap" href="https://sendrook.dev/sitemap-index.xml"><link rel="icon" href="/favicon.svg">',
      body: `<p>Get it.</p>
<a href="https://github.com/dante241/sendrook">gh</a>
<a href="https://github.com/dante241/sendrook/releases">releases</a>
<style>.b{background:url(data:image/svg+xml,abc)}</style>`,
    }),
  });
  const findings = checkDist({ dist, only: ['external'] });
  assert.deepEqual(findings, [], show(findings));
});

// ---------- parity (AC-02.a/e) ----------

test('ac02_missing_vi_pair_is_reported_as_parity', () => {
  const dist = makeDist({ 'vi/download/index.html': null });
  const findings = checkDist({ dist, only: ['parity'] });
  const parity = ofKind(findings, 'parity');
  assert.ok(
    parity.some((f) => f.file === 'download/index.html' || f.file === 'vi/download/index.html'),
    show(findings),
  );
});

test('ac02_vi_page_without_en_pair_is_reported_as_parity', () => {
  const dist = makeDist({
    'vi/extra/index.html': page({
      lang: 'vi',
      path: '/vi/extra/',
      title: 'Thêm | Sendrook',
      h1: 'Trang thêm',
      body: '<p>Nội dung riêng.</p>',
    }),
  });
  const findings = checkDist({ dist, only: ['parity'] });
  const parity = ofKind(findings, 'parity');
  assert.ok(
    parity.some((f) => f.file === 'vi/extra/index.html' || f.file === 'extra/index.html'),
    show(findings),
  );
});

test('ac02_404_without_vi_pair_is_not_reported', () => {
  const findings = checkDist({ dist: makeDist(), only: ['parity'] });
  assert.deepEqual(findings, [], show(findings));
});

test('ac02_vi_h1_equal_to_en_is_reported_as_parity', () => {
  const dist = makeDist({ 'vi/download/index.html': render('/vi/download/', { h1: EN['/download/'].h1 }) });
  const findings = checkDist({ dist, only: ['parity'] });
  assert.ok(has(findings, 'parity', 'vi/download/index.html'), show(findings));
});

test('ac02_vi_title_equal_to_en_is_reported_as_parity', () => {
  const dist = makeDist({ 'vi/download/index.html': render('/vi/download/', { title: EN['/download/'].title }) });
  const findings = checkDist({ dist, only: ['parity'] });
  assert.ok(has(findings, 'parity', 'vi/download/index.html'), show(findings));
});

test('ac02_vi_main_text_equal_to_en_is_reported_as_parity', () => {
  // h1 and title differ; only the main text is shared.
  const main = '<h2 id="sendrook-run">sendrook run</h2><p>Chạy từ cửa sổ dòng lệnh.</p>';
  const dist = makeDist({
    'docs/cli/index.html': render('/docs/cli/', { h1Outside: true, body: main }),
    'vi/docs/cli/index.html': render('/vi/docs/cli/', { h1Outside: true, body: main }),
  });
  const findings = checkDist({ dist, only: ['parity'] });
  assert.ok(has(findings, 'parity', 'vi/docs/cli/index.html'), show(findings));
});

test('ac02_vi_main_text_without_vietnamese_diacritics_is_reported_as_parity', () => {
  const dist = makeDist({
    'vi/download/index.html': render('/vi/download/', { h1: 'Sendrook vi', body: '<p>Get the app from Homebrew now.</p>' }),
  });
  const findings = checkDist({ dist, only: ['parity'] });
  assert.ok(has(findings, 'parity', 'vi/download/index.html'), show(findings));
});

test('ac02_starlight_fallback_notice_is_reported_as_parity', () => {
  const vi = makeDist({
    'vi/download/index.html': render('/vi/download/', {
      body: '<aside><p>Nội dung này hiện chưa có sẵn bằng ngôn ngữ của bạn.</p></aside><p>Tải ứng dụng về máy.</p>',
    }),
  });
  const viFindings = checkDist({ dist: vi, only: ['parity'] });
  assert.ok(has(viFindings, 'parity', 'vi/download/index.html'), show(viFindings));

  const en = makeDist({
    'download/index.html': render('/download/', {
      body: '<aside><p>This content is not available in your language yet.</p></aside><p>Get the app.</p>',
    }),
  });
  const enFindings = checkDist({ dist: en, only: ['parity'] });
  assert.ok(has(enFindings, 'parity', 'download/index.html'), show(enFindings));
});

// ---------- locale-links (AC-02.f) ----------

test('ac02_vi_page_link_to_en_page_without_hreflang_is_reported_as_locale_links', () => {
  const dist = makeDist({
    'vi/download/index.html': render('/vi/download/', { body: '<p>Tải về máy.</p><a href="/download/">Tải về</a>' }),
  });
  const findings = checkDist({ dist, only: ['locale-links'] });
  assert.ok(has(findings, 'locale-links', 'vi/download/index.html'), show(findings));
});

test('ac02_en_page_link_to_vi_page_without_hreflang_is_reported_as_locale_links', () => {
  const dist = makeDist({
    'download/index.html': render('/download/', { body: '<p>Get it.</p><a href="/vi/docs/cli/">CLI</a>' }),
  });
  const findings = checkDist({ dist, only: ['locale-links'] });
  assert.ok(has(findings, 'locale-links', 'download/index.html'), show(findings));
});

test('ac02_switcher_assets_and_external_links_are_not_reported_as_locale_links', () => {
  const dist = makeDist({
    'vi/download/index.html': render('/vi/download/', {
      body: `<p>Tải về máy.</p>
<a hreflang="en" href="/">English</a>
<a href="/_astro/hero.png">ảnh</a>
<a href="/pagefind/pagefind.js">tìm</a>
<a href="https://github.com/dante241/sendrook">GitHub</a>
<a href="mailto:hi@sendrook.dev">thư</a>
<select><option value="/download/">English</option></select>`,
    }),
  });
  const findings = checkDist({ dist, only: ['locale-links'] });
  assert.deepEqual(findings, [], show(findings));
});

// ---------- weight (AC-13.a/d) ----------

function homeWithScript(path, bytes, tag = 'script') {
  const ref =
    tag === 'script' ? '<script type="module" src="/_astro/big.js"></script>' : '<link rel="modulepreload" href="/_astro/big.js">';
  return { [fileOf(path)]: render(path, { head: ref }), '_astro/big.js': 'x'.repeat(bytes) };
}

test('ac13_home_with_160kb_script_is_reported_as_weight', () => {
  const findings = checkDist({ dist: makeDist(homeWithScript('/', 160_000)), only: ['weight'] });
  assert.ok(has(findings, 'weight', 'index.html'), show(findings));
  const vi = checkDist({ dist: makeDist(homeWithScript('/vi/', 160_000)), only: ['weight'] });
  assert.ok(has(vi, 'weight', 'vi/index.html'), show(vi));
});

test('ac13_modulepreload_counts_toward_weight', () => {
  const findings = checkDist({ dist: makeDist(homeWithScript('/', 160_000, 'modulepreload')), only: ['weight'] });
  assert.ok(has(findings, 'weight', 'index.html'), show(findings));
});

test('ac13_weight_limit_is_153600_bytes_inclusive', () => {
  // Size the script so html + app.css + app.js + big.js lands exactly on the limit, then one byte over.
  const probe = makeDist(homeWithScript('/', 1));
  const fixed = ['index.html', '_astro/app.css', '_astro/app.js'].reduce((n, f) => n + statSync(join(probe, f)).size, 0);
  const atLimit = checkDist({ dist: makeDist(homeWithScript('/', 153_600 - fixed)), only: ['weight'] });
  assert.deepEqual(atLimit, [], show(atLimit));
  const over = checkDist({ dist: makeDist(homeWithScript('/', 153_601 - fixed)), only: ['weight'] });
  assert.ok(has(over, 'weight', 'index.html'), show(over));
});

test('ac13_images_and_non_home_pages_do_not_count_toward_weight', () => {
  const dist = makeDist({
    '_astro/hero.png': Buffer.alloc(300_000),
    ...homeWithScript('/download/', 200_000),
  });
  const findings = checkDist({ dist, only: ['weight'] });
  assert.deepEqual(findings, [], show(findings));
});

// ---------- fonts (AC-13.c) ----------

test('ac13_font_files_in_dist_are_reported_as_fonts', () => {
  const dist = makeDist({ '_astro/inter.woff2': 'f', 'fonts/a.woff': 'f', 'fonts/b.ttf': 'f', 'fonts/c.otf': 'f' });
  const findings = checkDist({ dist, only: ['fonts'] });
  for (const f of ['_astro/inter.woff2', 'fonts/a.woff', 'fonts/b.ttf', 'fonts/c.otf'])
    assert.ok(has(findings, 'fonts', f), `${f}: ${show(findings)}`);
});

test('ac13_non_font_files_are_not_reported_as_fonts', () => {
  const dist = makeDist({ '_astro/logo.svg': '<svg></svg>', 'notes/woff2.txt': 'woff2' });
  const findings = checkDist({ dist, only: ['fonts'] });
  assert.deepEqual(findings, [], show(findings));
});

// ---------- emdash (AC-12.a/b) ----------

test('ac12_em_dash_in_main_text_is_reported_as_emdash', () => {
  const dist = makeDist({
    'vi/download/index.html': render('/vi/download/', { body: '<p>Tải về \u2014 nhanh gọn.</p>' }),
  });
  const findings = checkDist({ dist, only: ['emdash'] });
  assert.ok(has(findings, 'emdash', 'vi/download/index.html'), show(findings));
});

test('ac12_em_dash_outside_main_and_en_dash_are_not_reported', () => {
  const dist = makeDist({
    'download/index.html': render('/download/', {
      head: '<meta name="description" content="Sendrook \u2014 API client">',
      body: '<p>Pages 1\u20132 of the guide.</p>',
    }),
  });
  const findings = checkDist({ dist, only: ['emdash'] });
  assert.deepEqual(findings, [], show(findings));
});

test('ac12_em_dash_in_src_file_is_reported_with_src_relative_path', () => {
  const src = makeSrc({ 'content/docs/vi/index.md': '# Bắt đầu\n\nNhanh \u2014 gọn.\n' });
  const findings = checkDist({ dist: makeDist(), src, only: ['emdash'] });
  assert.ok(has(findings, 'emdash', 'content/docs/vi/index.md'), show(findings));
  const noSrc = checkDist({ dist: makeDist(), only: ['emdash'] });
  assert.deepEqual(noSrc, [], show(noSrc));
});

// ---------- logical-css (AC-12.c/d) ----------

test('ac12_physical_property_in_src_css_is_reported_as_logical_css', () => {
  const cases = [
    '.a{margin-left:4px}',
    '.a{padding-right:2px}',
    '.a{border-left:1px solid}',
    '.a{position:absolute;left:0}',
    '.a {\n  right: 0;\n}',
    '.a{text-align: right}',
    '.a{float:left}',
  ];
  for (const css of cases) {
    const src = makeSrc({ 'styles/site.css': css });
    const findings = checkDist({ dist: makeDist(), src, only: ['logical-css'] });
    assert.ok(has(findings, 'logical-css', 'styles/site.css'), `${css}: ${show(findings)}`);
  }
});

test('ac12_physical_property_in_astro_style_block_is_reported_as_logical_css', () => {
  const src = makeSrc({ 'components/Hero.astro': '---\n---\n<div class="h">x</div>\n<style>\n.h { text-align: left; }\n</style>\n' });
  const findings = checkDist({ dist: makeDist(), src, only: ['logical-css'] });
  assert.ok(has(findings, 'logical-css', 'components/Hero.astro'), show(findings));
});

test('ac12_logical_properties_markup_text_and_dist_css_are_not_reported', () => {
  const src = makeSrc({ 'styles/site.css': '.a{margin-inline-start:4px}\n' });
  const dist = makeDist({ '_astro/app.css': '.starlight{margin-left:4px;float:right}' });
  const findings = checkDist({ dist, src, only: ['logical-css'] });
  assert.deepEqual(findings, [], show(findings));
  const noSrc = checkDist({ dist, only: ['logical-css'] });
  assert.deepEqual(noSrc, [], show(noSrc));
});

// ---------- CLI ----------

function cli(args) {
  return spawnSync(process.execPath, [script, ...args], { encoding: 'utf8' });
}

test('ac10_cli_prints_one_line_per_finding_and_exits_1', () => {
  const dist = makeDist({ '_astro/inter.woff2': 'f' });
  const r = cli(['--dist', dist, '--only', 'fonts,links']);
  assert.equal(r.status, 1, r.stderr);
  const lines = r.stdout.trim().split('\n');
  assert.ok(
    lines.some((l) => l.startsWith('fonts _astro/inter.woff2: ')),
    r.stdout,
  );
  assert.equal(lines.at(-1), '1 findings');
});

test('ac10_cli_on_clean_fixture_exits_0', () => {
  const r = cli(['--dist', makeDist(), '--src', makeSrc()]);
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.equal(r.stdout.trim().split('\n').at(-1), '0 findings');
});
