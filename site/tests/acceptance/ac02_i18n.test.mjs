import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  EN_PAGES, ORIGIN, PAGES, VI_PAGES, byTag, counterpart, distPages, first, internalPath, isVi, page, text,
} from './lib.mjs';

const VI_MARKS = /[ạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹđ]/;
const FALLBACK = ['Nội dung này hiện chưa có sẵn bằng ngôn ngữ của bạn.', 'This content is not available in your language yet.'];
const titleOf = (p) => text(first(page(p).doc, 'title') ?? { children: [] }).trim();
const h1Of = (p) => byTag(page(p).doc, 'h1').map((h) => text(h).trim()).join('\n');

test('ac02_a_every_page_has_its_language_pair', () => {
  const pages = distPages();
  for (const p of pages) assert.ok(pages.includes(counterpart(p)), `${p} has pair ${counterpart(p)}`);
  for (const p of [...EN_PAGES, ...VI_PAGES]) assert.ok(pages.includes(p), `${p} built`);
});

test('ac02_b_html_lang_matches_locale', () => {
  for (const p of PAGES) {
    const html = first(page(p).doc, 'html');
    assert.equal(html?.attrs.lang, isVi(p) ? 'vi' : 'en', `${p} <html lang>`);
  }
});

test('ac02_c_hreflang_alternates_point_to_the_pair', () => {
  for (const p of PAGES) {
    const en = isVi(p) ? counterpart(p) : p;
    const vi = isVi(p) ? p : counterpart(p);
    const alts = byTag(page(p).doc, 'link').filter((l) => (l.attrs.rel ?? '').split(/\s+/).includes('alternate'));
    const has = (lang, href) => alts.some((l) => l.attrs.hreflang === lang && l.attrs.href === href);
    assert.ok(has('en', ORIGIN + en), `${p}: hreflang en -> ${ORIGIN + en}`);
    assert.ok(has('vi', ORIGIN + vi), `${p}: hreflang vi -> ${ORIGIN + vi}`);
  }
});

test('ac02_d_language_switch_points_to_the_pair', () => {
  for (const p of PAGES) {
    const body = first(page(p).doc, 'body');
    const pair = counterpart(p);
    const links = [...byTag(body, 'a').map((a) => a.attrs.href), ...byTag(body, 'option').map((o) => o.attrs.value)];
    assert.ok(links.includes(pair), `${p}: switch to ${pair}`);
  }
});

test('ac02_e_vi_pages_are_not_english_fallbacks', () => {
  for (const vi of VI_PAGES) {
    const en = counterpart(vi);
    assert.notEqual(page(vi).mainText.trim(), page(en).mainText.trim(), `${vi}: main text differs from ${en}`);
    assert.match(page(vi).mainText.toLowerCase(), VI_MARKS, `${vi}: main text has Vietnamese diacritics`);
    assert.notEqual(h1Of(vi), h1Of(en), `${vi}: <h1> differs from ${en}`);
    assert.notEqual(titleOf(vi), titleOf(en), `${vi}: <title> differs from ${en}`);
  }
  for (const p of PAGES) {
    const all = text(page(p).doc).normalize('NFC');
    for (const msg of FALLBACK) assert.ok(!all.includes(msg), `${p}: Starlight fallback notice "${msg}"`);
  }
});

const isPageLink = (pathname) =>
  !pathname.startsWith('/_astro/') && !pathname.startsWith('/pagefind/') && !/\.(?!html$)[a-z0-9]+$/i.test(pathname);

test('ac02_f_internal_links_stay_in_the_locale', () => {
  for (const p of PAGES) {
    for (const a of byTag(page(p).doc, 'a')) {
      if (a.attrs.hreflang !== undefined || a.attrs.href === undefined) continue;
      const t = internalPath(a.attrs.href, p);
      if (!t || !isPageLink(t.pathname)) continue;
      if (isVi(p)) assert.ok(t.pathname.startsWith('/vi/'), `${p}: <a href="${a.attrs.href}"> leaves /vi/`);
      else assert.ok(!t.pathname.startsWith('/vi/'), `${p}: <a href="${a.attrs.href}"> points into /vi/`);
    }
  }
});
