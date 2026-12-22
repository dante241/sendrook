// Offline checks on the built site: internal links, third-party requests, en/vi page pairs,
// locale-consistent links, home page weight, font files, em dashes and physical CSS properties.
// Usage: node site/scripts/check-dist.mjs [--dist <dir>] [--src <dir>] [--only <kind,...>]
// The dist defaults to `SITE_DIST`, then `site/dist`.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/** @typedef {{ kind: string, file: string, message: string }} Finding */

export const KINDS = ['links', 'external', 'parity', 'locale-links', 'weight', 'fonts', 'emdash', 'logical-css'];

const ORIGIN = 'https://sendrook.dev';
const HOST = 'sendrook.dev';
const WEIGHT_LIMIT = 153_600;
const FONT_EXT = new Set(['.woff', '.woff2', '.ttf', '.otf']);
const BINARY_EXT = new Set([
  '.png',
  '.jpg',
  '.jpeg',
  '.gif',
  '.webp',
  '.avif',
  '.ico',
  '.woff',
  '.woff2',
  '.ttf',
  '.otf',
  '.mp4',
  '.webm',
  '.pdf',
]);
const REQUEST_RELS = new Set([
  'stylesheet',
  'preload',
  'modulepreload',
  'prefetch',
  'preconnect',
  'dns-prefetch',
  'icon',
  'apple-touch-icon',
  'manifest',
]);
const REQUEST_ATTRS = {
  script: ['src'],
  img: ['src', 'srcset'],
  source: ['src', 'srcset'],
  iframe: ['src'],
  video: ['src', 'poster'],
  audio: ['src'],
  object: ['data'],
  embed: ['src'],
};
const TRACKERS = [
  'google-analytics',
  'googletagmanager',
  'gtag(',
  'plausible',
  'umami',
  'hotjar',
  'clarity.ms',
  'segment.com',
  'fonts.googleapis',
  'fonts.gstatic',
  'cdn.jsdelivr',
  'unpkg.com',
  'cdnjs',
];
const VI_MARKS = /[ạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹđ]/;
const FALLBACK_NOTICES = ['Nội dung này hiện chưa có sẵn bằng ngôn ngữ của bạn.', 'This content is not available in your language yet.'];
const PHYSICAL_CSS = [
  /\b(margin|padding|border)-(left|right)\b/,
  /(^|[;{\s])(left|right)\s*:/m,
  /text-align:\s*(left|right)/,
  /float:\s*(left|right)/,
];
const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', mdash: '\u2014', ndash: '\u2013' };

function walk(root, rel = '') {
  const out = [];
  for (const entry of readdirSync(join(root, rel), { withFileTypes: true })) {
    const path = rel ? `${rel}/${entry.name}` : entry.name;
    if (entry.isDirectory()) out.push(...walk(root, path));
    else if (entry.isFile()) out.push(path);
  }
  return out.sort();
}

function decode(s) {
  return s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e) => {
    if (e[0] === '#') return String.fromCodePoint(e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : Number(e.slice(1)));
    return ENTITIES[e.toLowerCase()] ?? m;
  });
}

// Comments and script bodies removed so their contents are never read as markup.
function markup(html) {
  return html.replace(/<!--[\s\S]*?-->/g, '').replace(/(<script\b[^>]*>)[\s\S]*?<\/script>/gi, '$1</script>');
}

function tags(html) {
  const out = [];
  for (const m of markup(html).matchAll(/<([a-zA-Z][\w-]*)\b((?:[^>"']|"[^"]*"|'[^']*')*)>/g)) {
    const attrs = {};
    for (const a of m[2].matchAll(/([^\s=/"']+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g)) {
      attrs[a[1].toLowerCase()] = decode(a[2] ?? a[3] ?? a[4] ?? '');
    }
    out.push({ name: m[1].toLowerCase(), attrs });
  }
  return out;
}

function srcsetUrls(value) {
  return value
    .split(',')
    .map((part) => part.trim().split(/\s+/)[0])
    .filter(Boolean);
}

function text(fragment) {
  return decode(
    fragment
      .replace(/<!--[\s\S]*?-->/g, '')
      .replace(/<(script|style)\b[\s\S]*?<\/\1>/gi, ' ')
      .replace(/<[^>]*>/g, ' '),
  )
    .replace(/\s+/g, ' ')
    .trim();
}

function element(html, name) {
  const m = html.match(new RegExp(`<${name}\\b[^>]*>([\\s\\S]*?)</${name}>`, 'i'));
  return m ? m[1] : null;
}

function mainText(html) {
  return text(element(html, 'main') ?? element(html, 'body') ?? html);
}

function pageUrl(file) {
  return `${ORIGIN}/${file.endsWith('index.html') ? file.slice(0, -'index.html'.length) : file}`;
}

// Same-site URL for a reference, or null when it leaves the site (other host, mailto:, data:, ...).
function internalUrl(ref, file) {
  const value = ref.trim();
  if (!value) return null;
  let url;
  try {
    url = new URL(value, pageUrl(file));
  } catch {
    return null;
  }
  return url.protocol === 'https:' && url.host === HOST ? url : null;
}

function isExternal(value) {
  return /^(https?:|\/\/)/i.test(value.trim());
}

export function checkDist({ dist, src, only } = {}) {
  const kinds = new Set(only && only.length ? only : KINDS);
  for (const k of kinds) if (!KINDS.includes(k)) throw new Error(`unknown kind: ${k}`);
  /** @type {Finding[]} */
  const findings = [];
  const add = (kind, file, message) => findings.push({ kind, file, message });

  const files = walk(dist);
  const fileSet = new Set(files);
  const htmlFiles = files.filter((f) => f.endsWith('.html'));
  const cache = new Map();
  const read = (f) => {
    if (!cache.has(f)) cache.set(f, readFileSync(join(dist, f), 'utf8'));
    return cache.get(f);
  };
  const idCache = new Map();
  const ids = (f) => {
    if (!idCache.has(f))
      idCache.set(
        f,
        new Set(
          tags(read(f))
            .map((t) => t.attrs.id)
            .filter((id) => id !== undefined),
        ),
      );
    return idCache.get(f);
  };
  const resolveFile = (pathname) => {
    const p = decodeURIComponent(pathname).replace(/^\/+/, '');
    const candidates = p === '' || p.endsWith('/') ? [`${p}index.html`] : [p, `${p}/index.html`, `${p}.html`];
    return candidates.find((c) => fileSet.has(c)) ?? null;
  };

  if (kinds.has('links')) {
    for (const file of htmlFiles) {
      for (const { name, attrs } of tags(read(file))) {
        const refs = [];
        if ((name === 'a' || name === 'link') && attrs.href !== undefined) refs.push(attrs.href);
        if (attrs.src !== undefined) refs.push(attrs.src);
        if (attrs.srcset !== undefined) refs.push(...srcsetUrls(attrs.srcset));
        for (const ref of refs) {
          const url = internalUrl(ref, file);
          if (!url) continue;
          const target = resolveFile(url.pathname);
          if (!target) {
            add('links', file, `${ref} does not resolve to a file in dist`);
            continue;
          }
          const id = url.hash ? decodeURIComponent(url.hash.slice(1)) : '';
          if (id && !(target.endsWith('.html') && ids(target).has(id))) add('links', file, `${ref}: no id="${id}" in ${target}`);
        }
      }
    }
  }

  if (kinds.has('external')) {
    const checkCss = (file, css) => {
      for (const m of css.matchAll(/url\(\s*(['"]?)([^'")]*)\1\s*\)/gi)) {
        if (isExternal(m[2])) add('external', file, `CSS url() points off-site: ${m[2]}`);
      }
      for (const m of css.matchAll(/@import\s+(['"])([^'"]*)\1/gi)) {
        if (isExternal(m[2])) add('external', file, `CSS @import points off-site: ${m[2]}`);
      }
    };
    for (const file of files) {
      if (file.endsWith('.html')) {
        const html = read(file);
        for (const { name, attrs } of tags(html)) {
          const values = [];
          if (name === 'link') {
            const rels = (attrs.rel ?? '').toLowerCase().split(/\s+/);
            if (attrs.href !== undefined && rels.some((r) => REQUEST_RELS.has(r))) values.push(attrs.href);
          }
          for (const attr of REQUEST_ATTRS[name] ?? []) {
            if (attrs[attr] === undefined) continue;
            values.push(...(attr === 'srcset' ? srcsetUrls(attrs[attr]) : [attrs[attr]]));
          }
          for (const v of values) if (isExternal(v)) add('external', file, `<${name}> requests ${v}`);
        }
        for (const m of html.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)) checkCss(file, m[1]);
      } else if (file.endsWith('.css')) {
        checkCss(file, read(file));
      }
      if (BINARY_EXT.has(extname(file).toLowerCase())) continue;
      const lower = read(file).toLowerCase();
      const hits = TRACKERS.filter((t) => lower.includes(t));
      if (hits.length) add('external', file, `tracker or CDN string: ${hits.join(', ')}`);
    }
  }

  const pages = htmlFiles.filter((f) => f === 'index.html' || f.endsWith('/index.html'));

  if (kinds.has('parity')) {
    for (const file of pages) {
      const vi = file.startsWith('vi/');
      const pair = vi ? file.slice(3) : `vi/${file}`;
      if (!fileSet.has(pair)) add('parity', file, `missing ${vi ? 'en' : 'vi'} pair ${pair}`);
      const html = read(file);
      const all = text(html);
      for (const notice of FALLBACK_NOTICES)
        if (all.includes(notice)) add('parity', file, 'contains the Starlight untranslated-content notice');
      if (!vi) continue;
      const main = mainText(html);
      if (!VI_MARKS.test(main.toLowerCase())) add('parity', file, 'main text has no Vietnamese diacritics');
      if (!fileSet.has(pair)) continue;
      const en = read(pair);
      if (main === mainText(en)) add('parity', file, 'main text is identical to the en page');
      for (const name of ['h1', 'title']) {
        const a = element(html, name);
        const b = element(en, name);
        if (a !== null && b !== null && text(a) === text(b)) add('parity', file, `<${name}> is identical to the en page`);
      }
    }
  }

  if (kinds.has('locale-links')) {
    for (const file of htmlFiles) {
      const vi = file.startsWith('vi/');
      for (const { name, attrs } of tags(read(file))) {
        if (name !== 'a' || attrs.href === undefined || attrs.hreflang !== undefined) continue;
        const url = internalUrl(attrs.href, file);
        if (!url) continue;
        const path = url.pathname;
        const last = path.slice(path.lastIndexOf('/') + 1);
        const asset = path.startsWith('/_astro/') || path.startsWith('/pagefind/') || (extname(last) !== '' && extname(last) !== '.html');
        if (asset) continue;
        const viPath = path === '/vi' || path.startsWith('/vi/');
        if (vi && !viPath) add('locale-links', file, `vi page links to non-vi page ${attrs.href}`);
        if (!vi && viPath) add('locale-links', file, `en page links to vi page ${attrs.href}`);
      }
    }
  }

  if (kinds.has('weight')) {
    for (const file of ['index.html', 'vi/index.html']) {
      if (!fileSet.has(file)) continue;
      const html = read(file);
      const refs = new Set();
      for (const { name, attrs } of tags(html)) {
        const rels = (attrs.rel ?? '').toLowerCase().split(/\s+/);
        if (name === 'link' && attrs.href !== undefined && (rels.includes('stylesheet') || rels.includes('modulepreload')))
          refs.add(attrs.href);
        if (name === 'script' && attrs.src !== undefined) refs.add(attrs.src);
      }
      const targets = new Set();
      for (const ref of refs) {
        const url = internalUrl(ref, file);
        const target = url && resolveFile(url.pathname);
        if (target) targets.add(target);
      }
      let bytes = Buffer.byteLength(html);
      for (const t of targets) bytes += statSync(join(dist, t)).size;
      if (bytes > WEIGHT_LIMIT) add('weight', file, `${bytes} bytes of HTML, CSS and JS exceeds ${WEIGHT_LIMIT}`);
    }
  }

  if (kinds.has('fonts')) {
    for (const file of files) if (FONT_EXT.has(extname(file).toLowerCase())) add('fonts', file, 'font file in dist');
  }

  if (kinds.has('emdash')) {
    for (const file of htmlFiles) if (mainText(read(file)).includes('\u2014')) add('emdash', file, 'em dash in main text');
    if (src) {
      for (const file of walk(src)) {
        if (BINARY_EXT.has(extname(file).toLowerCase())) continue;
        if (readFileSync(join(src, file), 'utf8').includes('\u2014')) add('emdash', file, 'em dash in source file');
      }
    }
  }

  if (kinds.has('logical-css') && src) {
    for (const file of walk(src)) {
      let blocks;
      if (file.endsWith('.css')) blocks = [readFileSync(join(src, file), 'utf8')];
      else if (file.endsWith('.astro')) {
        blocks = [...readFileSync(join(src, file), 'utf8').matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)].map((m) => m[1]);
      } else continue;
      for (const block of blocks) {
        const css = block.replace(/\/\*[\s\S]*?\*\//g, '');
        const hit = PHYSICAL_CSS.find((re) => re.test(css));
        if (hit) add('logical-css', file, `physical CSS property matches ${hit}`);
      }
    }
  }

  return findings;
}

function parseArgs(argv) {
  const opts = {
    dist: resolve(process.env.SITE_DIST ?? fileURLToPath(new URL('../dist', import.meta.url))),
    src: undefined,
    only: undefined,
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    const value = argv[i + 1];
    if (arg === '--dist') opts.dist = resolve(value);
    else if (arg === '--src') opts.src = resolve(value);
    else if (arg === '--only') opts.only = value.split(',').filter(Boolean);
    else throw new Error(`unknown argument: ${arg}`);
    i++;
  }
  return opts;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const findings = checkDist(parseArgs(process.argv.slice(2)));
  for (const f of findings) console.log(`${f.kind} ${f.file}: ${f.message}`);
  console.log(`${findings.length} findings`);
  process.exitCode = findings.length ? 1 : 0;
}
