// Home page, English at / and Vietnamese at /vi/, checked on the built site.
// Headline, features, privacy sentence, calls to action, title and description on both homes; footer and
// header links on / and /vi/ only (the download pages have their own tests); light/dark pictures resolving
// to dist files; and image loading (first image not lazy, the rest lazy).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const siteDir = fileURLToPath(new URL('../../', import.meta.url));
const distDir = process.env.SITE_DIST || join(siteDir, 'dist');
const ORIGIN = 'https://sendrook.dev';
const GITHUB = 'https://github.com/dante241/sendrook';
const HOMES = ['/', '/vi/'];

// ---------- a small HTML tree (standard library only) ----------

const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr']);
const RAW = new Set(['script', 'style', 'textarea', 'title']);
const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0', middot: '\u00b7', hellip: '\u2026' };
const decode = (s) =>
  s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e) =>
    e[0] === '#' ? String.fromCodePoint(e[1].toLowerCase() === 'x' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10)) : (ENTITIES[e.toLowerCase()] ?? m),
  );
const TOKEN = /<!--[\s\S]*?-->|<![^>]*>|<\/([A-Za-z][\w:-]*)\s*>|<([A-Za-z][\w:-]*)((?:\s+[^\s"'>/=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+))?)*)\s*\/?>/g;
const ATTR = /([^\s"'>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;

function parse(html) {
  const root = { tag: '#root', attrs: {}, children: [] };
  const stack = [root];
  let last = 0;
  const pushText = (s) => s && stack.at(-1).children.push(decode(s));
  for (let m; (m = TOKEN.exec(html)); ) {
    pushText(html.slice(last, m.index));
    last = TOKEN.lastIndex;
    if (m[1]) {
      const name = m[1].toLowerCase();
      const at = stack.findLastIndex((e) => e.tag === name);
      if (at > 0) stack.length = at;
    } else if (m[2]) {
      const attrs = {};
      for (const a of (m[3] ?? '').matchAll(ATTR)) attrs[a[1].toLowerCase()] = decode(a[2] ?? a[3] ?? a[4] ?? '');
      const el = { tag: m[2].toLowerCase(), attrs, children: [] };
      stack.at(-1).children.push(el);
      if (RAW.has(el.tag)) {
        const end = html.toLowerCase().indexOf(`</${el.tag}`, last);
        const stop = end < 0 ? html.length : end;
        if (el.tag === 'title') el.children.push(decode(html.slice(last, stop)));
        TOKEN.lastIndex = last = stop;
      } else if (!VOID.has(el.tag)) stack.push(el);
    }
  }
  pushText(html.slice(last));
  return root;
}

const isEl = (n) => typeof n === 'object';
function findAll(node, pred, out = []) {
  for (const c of node.children) {
    if (!isEl(c)) continue;
    if (pred(c)) out.push(c);
    findAll(c, pred, out);
  }
  return out;
}
const byTag = (node, tag) => findAll(node, (e) => e.tag === tag);
const first = (node, tag) => byTag(node, tag)[0];
const text = (node) => node.children.map((c) => (isEl(c) ? text(c) : c)).join('').replace(/\s+/g, ' ').normalize('NFC');
const hrefs = (node) => byTag(node, 'a').map((a) => a.attrs.href);

const cache = new Map();
function page(path) {
  if (!cache.has(path)) {
    const file = join(distDir, path, 'index.html');
    assert.ok(existsSync(file), `built page ${path} exists at ${file}`);
    const doc = parse(readFileSync(file, 'utf8'));
    const main = first(doc, 'main');
    assert.ok(main, `${path}: has <main>`);
    cache.set(path, { doc, main, mainText: text(main) });
  }
  return cache.get(path);
}

// ---------- images ----------

const srcsetUrls = (v) => (v ?? '').split(',').map((c) => c.trim().split(/\s+/)[0]).filter(Boolean);

// The dist file served for a same-origin image URL, or null.
function distFile(url, from) {
  const u = new URL(url, ORIGIN + from);
  if (u.origin !== ORIGIN) return null;
  const file = join(distDir, decodeURIComponent(u.pathname));
  return existsSync(file) && statSync(file).isFile() ? file : null;
}


function pictures(path) {
  return byTag(page(path).main, 'picture').map((pic) => {
    const dark = byTag(pic, 'source').find((s) => (s.attrs.media ?? '').replace(/\s+/g, '') === '(prefers-color-scheme:dark)');
    return { pic, dark, img: first(pic, 'img') };
  });
}

// ---------- page content and links ----------

test('ac03_a_one_h1_and_intro', () => {
  for (const p of HOMES) assert.equal(byTag(page(p).doc, 'h1').length, 1, `${p}: exactly one <h1>`);
  const en = page('/').mainText;
  assert.ok(en.includes('Local-first'), '/ main has "Local-first"');
  assert.ok(en.includes('API client'), '/ main has "API client"');
});

test('ac03_b_feature_list_names_the_protocols', () => {
  for (const p of HOMES) {
    const t = page(p).mainText.toLowerCase();
    for (const w of ['GraphQL', 'gRPC', 'WebSocket', 'YAML', 'git', 'CLI']) assert.ok(t.includes(w.toLowerCase()), `${p}: main has ${w}`);
    const features = findAll(page(p).main, (e) => e.attrs.id === 'features')[0];
    assert.ok(features, `${p}: element id="features" in main`);
    const items = byTag(features, 'li');
    assert.ok(items.length >= 6, `${p}: #features has >= 6 <li> (got ${items.length})`);
  }
});

test('ac03_c_privacy_sentence', () => {
  const en = page('/').mainText.toLowerCase();
  assert.ok(en.includes('no account'), '/ main has "no account"');
  assert.ok(en.includes('telemetry'), '/ main has "telemetry"');
  const vi = page('/vi/').mainText.toLowerCase();
  assert.ok(vi.includes('tài khoản'.normalize('NFC')), '/vi/ main has "tài khoản"');
  assert.ok(vi.includes('telemetry'), '/vi/ main has "telemetry"');
});

test('ac03_d_calls_to_action_in_the_same_language', () => {
  const en = hrefs(page('/').main);
  assert.ok(en.includes('/download/'), '/ main links /download/');
  assert.ok(en.includes('/docs/quick-start/'), '/ main links /docs/quick-start/');
  const vi = hrefs(page('/vi/').main);
  assert.ok(vi.includes('/vi/download/'), '/vi/ main links /vi/download/');
  assert.ok(vi.includes('/vi/docs/quick-start/'), '/vi/ main links /vi/docs/quick-start/');
  assert.ok(!hrefs(page('/vi/').doc).includes('/download/'), '/vi/ has no href="/download/"');
});

test('ac03_e_footer_license_and_github', () => {
  for (const p of HOMES) {
    const footer = first(page(p).doc, 'footer');
    assert.ok(footer, `${p}: <footer>`);
    assert.ok(text(footer).includes('MIT OR Apache-2.0'), `${p}: footer has "MIT OR Apache-2.0"`);
    assert.ok(hrefs(footer).includes(GITHUB), `${p}: footer links ${GITHUB}`);
  }
});

test('ac03_f_header_links_home_download_quick_start', () => {
  for (const p of HOMES) {
    const header = first(page(p).doc, 'header');
    assert.ok(header, `${p}: <header>`);
    const pre = p === '/vi/' ? '/vi' : '';
    for (const target of [pre + '/', pre + '/download/', pre + '/docs/quick-start/']) {
      assert.ok(hrefs(header).includes(target), `${p}: header links ${target}`);
    }
  }
});

test('ac03_g_title_and_description', () => {
  const title = text(first(page('/').doc, 'title') ?? { children: [] });
  assert.ok(title.includes('Sendrook'), '/: <title> has "Sendrook"');
  for (const p of HOMES) {
    const desc = byTag(page(p).doc, 'meta').find((m) => m.attrs.name === 'description');
    assert.ok(desc?.attrs.content?.trim(), `${p}: non-empty <meta name="description">`);
  }
});

// ---------- pictures ----------

test('ac04_d_home_pictures_with_dark_source', () => {
  for (const p of HOMES) {
    const pics = pictures(p);
    assert.ok(pics.length >= 4, `${p}: >= 4 <picture> in main (got ${pics.length})`);
    for (const { dark, img } of pics) {
      assert.ok(dark?.attrs.srcset, `${p}: <picture> has <source media="(prefers-color-scheme: dark)" srcset>`);
      assert.ok(img?.attrs.src, `${p}: <picture> has <img src>`);
      const urls = [...srcsetUrls(dark.attrs.srcset), img.attrs.src];
      for (const u of urls) assert.ok(distFile(u, p), `${p}: image ${u} is a file in dist`);
    }
  }
});

test('ac04_e_home_images_have_alt_width_height', () => {
  for (const p of HOMES) {
    for (const img of byTag(page(p).main, 'img')) {
      assert.ok(img.attrs.alt?.trim(), `${p}: <img src="${img.attrs.src}"> has non-empty alt`);
      assert.ok(img.attrs.width, `${p}: <img src="${img.attrs.src}"> has width`);
      assert.ok(img.attrs.height, `${p}: <img src="${img.attrs.src}"> has height`);
    }
  }
});

// ---------- image loading ----------

test('ac13_b_hero_eager_other_images_lazy', () => {
  for (const p of HOMES) {
    const imgs = byTag(page(p).main, 'img');
    assert.ok(imgs.length > 0, `${p}: main has a first <img>`);
    const [hero, ...rest] = imgs;
    assert.notEqual(hero.attrs.loading, 'lazy', `${p}: first <img> in main is not lazy`);
    for (const img of rest) assert.equal(img.attrs.loading, 'lazy', `${p}: <img src="${img.attrs.src}"> is lazy`);
  }
});
