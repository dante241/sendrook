#!/usr/bin/env node
// Layout checker for the built site: serves the dist with node:http on 127.0.0.1, opens every page in
// headless Chrome over the DevTools protocol at widths 375, 768 and 1280 (height 900) in the light and
// dark colour schemes, and reports text that scrolls the page sideways, overlaps or is cut, body text
// below 4.5:1 contrast, requests to another origin, and a body background that ignores the theme.
//
//   node site/scripts/layout.mjs [--dist <dir>] [--out <dir>] [--self-test]
//
// The dist defaults to `SITE_DIST`, then `site/dist`; `--out` defaults to a new temporary directory and
// receives `REPORT.md` and `report.json`. Exits 0 when clean, 1 on any finding, 2 when Chrome cannot run.
// `--self-test` checks a page broken on purpose (or the page in `--dist`) and exits 0 only when every
// kind `hscroll`, `overlap`, `clip`, `contrast`, `external` is found.
// Chrome comes from `CHROME_PATH`, else the macOS install, else `google-chrome` on PATH.
import { spawn } from 'node:child_process';
import { createReadStream, mkdirSync, mkdtempSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { dirname, extname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const WIDTHS = [375, 768, 1280];
const THEMES = ['light', 'dark'];
const HEIGHT = 900;
const LOAD_MS = 20000;
const SELF_TEST_KINDS = ['hscroll', 'overlap', 'clip', 'contrast', 'external'];

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.avif': 'image/avif',
  '.ico': 'image/x-icon',
  '.woff2': 'font/woff2',
  '.woff': 'font/woff',
  '.xml': 'application/xml',
  '.txt': 'text/plain; charset=utf-8',
};

/** Chrome could not start or its DevTools endpoint could not be reached. */
class ChromeError extends Error {}

function chromePath() {
  if (process.env.CHROME_PATH) return process.env.CHROME_PATH;
  if (process.platform === 'darwin') return '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
  return 'google-chrome';
}

/**
 * Every page of `dist` (an `index.html`, served at its directory URL), relative with `/` separators,
 * sorted. Other `.html` files such as `404.html` have no URL of their own and are not pages.
 */
function pageFiles(dist) {
  const out = [];
  const walk = (dir) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const p = join(dir, e.name);
      if (e.isDirectory()) walk(p);
      else if (e.name === 'index.html') out.push(relative(dist, p).split(sep).join('/'));
    }
  };
  walk(dist);
  return out.sort();
}

/** The URL path that serves `file`: directory index pages get their directory URL. */
function urlPath(file) {
  if (file === 'index.html') return '/';
  if (file.endsWith('/index.html')) return `/${file.slice(0, -'index.html'.length)}`;
  return `/${file}`;
}

function serve(dist) {
  const root = resolve(dist);
  const server = createServer((req, res) => {
    let path;
    try {
      path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
    } catch {
      res.writeHead(400).end();
      return;
    }
    let file = resolve(root, `.${path}`);
    if (file !== root && !file.startsWith(root + sep)) {
      res.writeHead(403).end();
      return;
    }
    try {
      if (statSync(file).isDirectory()) file = join(file, 'index.html');
      if (!statSync(file).isFile()) throw new Error('not a file');
    } catch {
      res.writeHead(404, { 'content-type': 'text/plain' }).end('not found');
      return;
    }
    res.writeHead(200, { 'content-type': TYPES[extname(file).toLowerCase()] ?? 'application/octet-stream' });
    createReadStream(file).pipe(res);
  });
  return new Promise((ok, fail) => {
    server.once('error', fail);
    server.listen(0, '127.0.0.1', () => ok({ server, origin: `http://127.0.0.1:${server.address().port}` }));
  });
}

/** Starts headless Chrome; resolves the process and its browser DevTools websocket URL. */
function launch(profile) {
  const args = [
    '--headless=new',
    '--remote-debugging-port=0',
    `--user-data-dir=${profile}`,
    '--hide-scrollbars',
    '--force-device-scale-factor=1',
    '--disable-gpu',
    '--no-first-run',
    '--no-default-browser-check',
    '--disable-background-networking',
    '--disable-component-update',
    '--disable-extensions',
    '--disable-sync',
    '--mute-audio',
  ];
  if (process.platform === 'linux') args.push('--no-sandbox');
  args.push('about:blank');
  let proc;
  try {
    proc = spawn(chromePath(), args, { stdio: ['ignore', 'ignore', 'pipe'] });
  } catch (e) {
    return Promise.reject(new ChromeError(`cannot start Chrome (${chromePath()}): ${e.message}`));
  }
  return new Promise((ok, fail) => {
    let log = '';
    const timer = setTimeout(() => {
      proc.kill('SIGKILL');
      fail(new ChromeError(`Chrome did not open DevTools within ${LOAD_MS} ms:\n${log}`));
    }, LOAD_MS);
    const onData = (chunk) => {
      log += chunk;
      const m = log.match(/DevTools listening on (ws:\/\/\S+)/);
      if (m) {
        clearTimeout(timer);
        proc.stderr.off('data', onData);
        proc.stderr.resume();
        ok({ proc, url: m[1] });
      }
    };
    proc.stderr.setEncoding('utf8').on('data', onData);
    proc.once('error', (e) => {
      clearTimeout(timer);
      fail(new ChromeError(`cannot start Chrome (${chromePath()}): ${e.message}`));
    });
    proc.once('exit', (code) => {
      clearTimeout(timer);
      fail(new ChromeError(`Chrome exited (${code}) before DevTools was ready:\n${log}`));
    });
  });
}

/** A minimal DevTools protocol client over one websocket (flattened target sessions). */
async function connect(url) {
  const ws = new WebSocket(url);
  await new Promise((ok, fail) => {
    ws.onopen = ok;
    ws.onerror = () => fail(new ChromeError(`cannot connect to DevTools at ${url}`));
  });
  let next = 0;
  const pending = new Map();
  const listeners = new Set();
  ws.onmessage = (e) => {
    const msg = JSON.parse(e.data);
    if (msg.id === undefined) {
      for (const l of listeners) l(msg);
      return;
    }
    const p = pending.get(msg.id);
    if (!p) return;
    pending.delete(msg.id);
    if (msg.error) p.reject(new Error(`${p.method}: ${msg.error.message}`));
    else p.resolve(msg.result);
  };
  ws.onclose = () => {
    for (const p of pending.values()) p.reject(new ChromeError('DevTools connection closed'));
    pending.clear();
  };
  const send = (method, params = {}, sessionId) =>
    new Promise((ok, fail) => {
      const id = ++next;
      pending.set(id, { resolve: ok, reject: fail, method });
      ws.send(JSON.stringify({ id, method, params, sessionId }));
    });
  return { send, on: (l) => listeners.add(l), close: () => ws.close() };
}

const SETTLE = `document.fonts.ready
  .then(() => Promise.all(document.getAnimations()
    .filter((a) => Number.isFinite(a.effect?.getComputedTiming().endTime))
    .map((a) => a.finished.catch(() => {}))))
  .then(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(true)))))`;

/**
 * Runs in the page; returns `{ kind, message }` findings for the current viewport and scheme.
 * - `hscroll`: the document is wider than its viewport.
 * - `overlap`: text boxes of two visible elements, neither inside the other and not on the lines of the
 *   same block, intersect by at least 2 px in both directions.
 * - `clip`: text cut by an ancestor's overflow (or the window) without a `text-overflow: ellipsis`;
 *   scrollable containers, `pre` and `[data-hscroll]` are exempt.
 * - `contrast`: body text (`p, li, td, th, h1-h6, a, dt, dd, label, figcaption, summary` with text of its
 *   own, in `main`, `header`, `nav` or `footer`, outside `pre`/`code`) below 4.5:1 against the nearest
 *   opaque background behind it.
 * - `theme`: the body background's relative luminance is not below 0.2 in dark or above 0.8 in light.
 */
function pageChecks(theme) {
  const findings = [];
  const styles = new Map();
  const css = (el) => {
    let s = styles.get(el);
    if (!s) styles.set(el, (s = getComputedStyle(el)));
    return s;
  };
  const describe = (el) => {
    const parts = [];
    for (let e = el, i = 0; e && e.nodeType === 1 && i < 3; e = e.parentElement, i++) {
      let s = e.tagName.toLowerCase();
      if (e.id) s += `#${e.id}`;
      const cls = [...e.classList].slice(0, 2);
      if (cls.length) s += `.${cls.join('.')}`;
      parts.unshift(s);
    }
    return parts.join(' > ');
  };
  const quote = (text) => {
    const t = text.trim().replace(/\s+/g, ' ');
    return `"${t.length > 40 ? `${t.slice(0, 40)}...` : t}"`;
  };
  // Also catches content the browser lays out but does not paint, e.g. the body of a closed <details>.
  const hidden = (el) => !el.checkVisibility({ visibilityProperty: true, opacityProperty: true });
  const visuallyHidden = (el) => {
    for (let e = el; e; e = e.parentElement) {
      const s = css(e);
      if (s.clip !== 'auto' || s.clipPath !== 'none') return true;
    }
    return false;
  };

  // Colours: any CSS colour string to [r, g, b, a] (0-255, a 0-1) through a 1 px canvas.
  const ctx = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true });
  const colours = new Map();
  const rgba = (value) => {
    let c = colours.get(value);
    if (c) return c;
    ctx.clearRect(0, 0, 1, 1);
    ctx.fillStyle = '#000';
    ctx.fillStyle = value;
    ctx.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
    c = a === 0 ? [0, 0, 0, 0] : [r, g, b, a / 255];
    colours.set(value, c);
    return c;
  };
  const over = (top, under) => {
    const a = top[3] + under[3] * (1 - top[3]);
    if (a === 0) return [0, 0, 0, 0];
    const mix = (i) => (top[i] * top[3] + under[i] * under[3] * (1 - top[3])) / a;
    return [mix(0), mix(1), mix(2), a];
  };
  const darkCanvas =
    matchMedia('(prefers-color-scheme: dark)').matches && /dark/.test(css(document.documentElement).colorScheme);
  const canvas = darkCanvas ? [18, 18, 18, 1] : [255, 255, 255, 1];
  /** The opaque colour behind `el`'s content: its own and its ancestors' backgrounds over the canvas. */
  const background = (el) => {
    const layers = [];
    for (let e = el; e; e = e.parentElement) {
      const c = rgba(css(e).backgroundColor);
      if (c[3] === 0) continue;
      layers.push(c);
      if (c[3] === 1) break;
    }
    let bg = canvas;
    for (let i = layers.length - 1; i >= 0; i--) bg = over(layers[i], bg);
    return bg;
  };
  const luminance = ([r, g, b]) => {
    const ch = (v) => {
      const s = v / 255;
      return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b);
  };
  const ratio = (a, b) => {
    const [l1, l2] = [luminance(a), luminance(b)].sort((x, y) => y - x);
    return (l1 + 0.05) / (l2 + 0.05);
  };

  // Horizontal scroll.
  const vw = document.documentElement.clientWidth;
  const scroller = document.scrollingElement ?? document.documentElement;
  const docScrolls = scroller.scrollWidth > scroller.clientWidth;
  if (docScrolls) {
    findings.push({ kind: 'hscroll', message: `document is ${scroller.scrollWidth} px wide in ${scroller.clientWidth} px` });
  }

  // Text boxes, shared by the overlap and clip checks.
  const INLINE = new Set(['inline', 'contents']);
  const flowOf = (el) => {
    for (let e = el; e; e = e.parentElement) if (!INLINE.has(css(e).display)) return e;
    return document.body;
  };
  const texts = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let t = walker.nextNode(); t; t = walker.nextNode()) {
    const owner = t.parentElement;
    if (!owner || !t.data.trim()) continue;
    if (owner.closest('script, style, noscript, template, select, textarea, svg')) continue;
    if (hidden(owner) || visuallyHidden(owner)) continue;
    const range = document.createRange();
    range.selectNodeContents(t);
    const rects = [...range.getClientRects()].filter((r) => r.width > 0 && r.height > 0);
    if (rects.length) texts.push({ node: t, owner, flow: flowOf(owner), rects });
  }

  // Cut text.
  const clipsX = (s) => s.overflowX !== 'visible';
  const scrollable = (s) => s.overflowX === 'auto' || s.overflowX === 'scroll';
  const makesCB = (s, pos) =>
    s.transform !== 'none' ||
    s.filter !== 'none' ||
    s.perspective !== 'none' ||
    /paint|layout|strict|content/.test(s.contain) ||
    (pos === 'absolute' && s.position !== 'static');
  const clippers = (node) => {
    const out = [];
    let need = 'static';
    for (let a = node.parentElement; a; a = a.parentElement) {
      const s = css(a);
      if (need !== 'static' && !makesCB(s, need)) continue;
      if (clipsX(s) && a !== document.documentElement && a !== document.body) out.push(a);
      need = s.position === 'absolute' || s.position === 'fixed' ? s.position : 'static';
    }
    return out;
  };
  const padBox = (el) => {
    const r = el.getBoundingClientRect();
    const left = r.left + el.clientLeft;
    return { left, right: left + el.clientWidth };
  };
  const BLOCK_CONTAINER = /^(block|inline-block|flow-root|list-item|table-cell|table-caption)$/;
  const ellipsizes = (a, parent) => {
    const s = css(a);
    if (s.textOverflow !== 'ellipsis' || !BLOCK_CONTAINER.test(s.display)) return false;
    const between = [];
    for (let e = parent; e && e !== a; e = e.parentElement) between.push(e);
    let k = -1;
    between.forEach((e, i) => {
      if (css(e).display.startsWith('inline-')) k = i;
    });
    return between.slice(k + 1).every((e) => INLINE.has(css(e).display));
  };
  const clipped = new Set();
  for (const { node, owner, rects } of texts) {
    if (clipped.has(owner)) continue;
    let left = Math.min(...rects.map((r) => r.left));
    let right = Math.max(...rects.map((r) => r.right));
    let by = null;
    for (const a of clippers(node)) {
      const s = css(a);
      const box = padBox(a);
      if (scrollable(s) || a.matches('pre, [data-hscroll]') || box.right - box.left < 2) {
        by = 'exempt';
        break;
      }
      if (right <= box.right + 1 && left >= box.left - 1) continue;
      if (ellipsizes(a, owner)) {
        left = Math.max(left, box.left);
        right = Math.min(right, box.right);
        continue;
      }
      by = a;
      break;
    }
    if (by === null && !docScrolls && (right > vw + 1 || left < -1)) by = 'the window';
    if (by && by !== 'exempt') {
      clipped.add(owner);
      findings.push({
        kind: 'clip',
        message: `${quote(node.data)} in ${describe(owner)} cut by ${typeof by === 'string' ? by : describe(by)}`,
      });
    }
  }

  // Overlapping text.
  const boxes = texts.flatMap((t) => t.rects.map((r) => ({ t, r }))).sort((a, b) => a.r.top - b.r.top);
  const pairs = new Set();
  for (let i = 0; i < boxes.length; i++) {
    const a = boxes[i];
    for (let j = i + 1; j < boxes.length && boxes[j].r.top <= a.r.bottom - 2; j++) {
      const b = boxes[j];
      if (a.t.flow === b.t.flow || a.t.owner.contains(b.t.owner) || b.t.owner.contains(a.t.owner)) continue;
      const w = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
      const h = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
      if (w < 2 || h < 2) continue;
      const key = [a.t.owner, b.t.owner];
      if ([...pairs].some(([x, y]) => (x === key[0] && y === key[1]) || (x === key[1] && y === key[0]))) continue;
      pairs.add(key);
      findings.push({
        kind: 'overlap',
        message: `${quote(a.t.node.data)} in ${describe(a.t.owner)} overlaps ${quote(b.t.node.data)} in ${describe(b.t.owner)} by ${Math.round(w)}x${Math.round(h)} px`,
      });
    }
  }

  // Body text contrast.
  const TEXT = 'p, li, td, th, h1, h2, h3, h4, h5, h6, a, dt, dd, label, figcaption, summary';
  for (const el of document.querySelectorAll(TEXT)) {
    if (!el.closest('main, header, nav, footer') || el.closest('pre, code')) continue;
    if (![...el.childNodes].some((n) => n.nodeType === 3 && n.data.trim())) continue;
    if (hidden(el) || visuallyHidden(el) || !el.getClientRects().length) continue;
    const bg = background(el);
    const fg = over(rgba(css(el).color), bg);
    const r = ratio(fg, bg);
    if (r < 4.5) {
      findings.push({ kind: 'contrast', message: `${describe(el)} ${quote(el.textContent)} at ${r.toFixed(2)}:1` });
    }
  }

  // Theme.
  const lum = luminance(background(document.body));
  if (theme === 'dark' ? !(lum < 0.2) : !(lum > 0.8)) {
    findings.push({ kind: 'theme', message: `body background luminance ${lum.toFixed(3)} in ${theme}` });
  }
  return findings;
}

/** Opens every page of `dist` at every width and theme; returns the number of combinations and the findings. */
async function check(dist) {
  const files = pageFiles(dist);
  const { server, origin } = await serve(dist);
  const profile = mkdtempSync(join(tmpdir(), 'layout-chrome-'));
  let proc;
  let cdp;
  try {
    const launched = await launch(profile);
    proc = launched.proc;
    cdp = await connect(launched.url);
    const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    const send = (method, params) => cdp.send(method, params, sessionId);
    let requests = [];
    let loaded = null;
    cdp.on((msg) => {
      if (msg.sessionId !== sessionId) return;
      if (msg.method === 'Network.requestWillBeSent') requests.push(msg.params.request.url);
      else if (msg.method === 'Page.loadEventFired') loaded?.();
    });
    await send('Page.enable');
    await send('Network.enable');
    await send('Network.setCacheDisabled', { cacheDisabled: true });
    const evaluate = async (expression) => {
      const { result, exceptionDetails } = await send('Runtime.evaluate', {
        expression,
        awaitPromise: true,
        returnByValue: true,
      });
      if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
      return result.value;
    };

    const findings = [];
    let combos = 0;
    for (const file of files) {
      for (const width of WIDTHS) {
        for (const theme of THEMES) {
          await send('Emulation.setDeviceMetricsOverride', { width, height: HEIGHT, deviceScaleFactor: 1, mobile: false });
          await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
          requests = [];
          let timer;
          const load = new Promise((ok) => {
            loaded = ok;
            timer = setTimeout(ok, LOAD_MS);
          });
          await send('Page.navigate', { url: origin + urlPath(file) });
          await load;
          clearTimeout(timer);
          loaded = null;
          await evaluate(SETTLE);
          for (const f of await evaluate(`(${pageChecks})(${JSON.stringify(theme)})`)) {
            findings.push({ kind: f.kind, file, message: f.message, width, theme });
          }
          for (const url of new Set(requests)) {
            if (/^(data|blob|about):/.test(url)) continue;
            let other;
            try {
              other = new URL(url).origin !== origin;
            } catch {
              other = true;
            }
            if (other) findings.push({ kind: 'external', file, message: `request to ${url}`, width, theme });
          }
          combos++;
        }
      }
    }
    return { combos, findings };
  } finally {
    if (cdp) {
      await cdp.send('Browser.close').catch(() => {});
      cdp.close();
    }
    if (proc && proc.exitCode === null && proc.signalCode === null) {
      const exited = new Promise((r) => proc.once('exit', r));
      proc.kill();
      await exited;
    }
    server.close();
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
  }
}

function writeReport(out, { combos, findings }, dist) {
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, 'report.json'), `${JSON.stringify({ combos, findings }, null, 2)}\n`);
  const lines = [
    '# Layout report',
    '',
    `Dist: \`${relative(process.cwd(), dist).split(sep).join('/') || '.'}\``,
    '',
    `Combinations checked: ${combos} (pages x widths ${WIDTHS.join(', ')} x themes ${THEMES.join(', ')})`,
    '',
    `Findings: ${findings.length}`,
    '',
  ];
  if (findings.length) {
    lines.push('| Kind | File | Width | Theme | Message |', '|---|---|---|---|---|');
    for (const f of findings) {
      lines.push(`| ${f.kind} | ${f.file} | ${f.width} | ${f.theme} | ${f.message.replace(/\|/g, '\\|')} |`);
    }
    lines.push('');
  }
  writeFileSync(join(out, 'REPORT.md'), lines.join('\n'));
}

/** Checks `dist` and writes `REPORT.md` + `report.json` to `out`. */
export async function run({ dist, out }) {
  const result = await check(dist);
  writeReport(out, result, dist);
  return result;
}

const SELF_TEST_PAGE = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Layout self-test</title>
<link rel="icon" href="data:,">
<style>
:root { color-scheme: light dark; }
body { margin: 0; padding: 16px; background: #ffffff; color: #111111; font: 16px/1.5 system-ui, sans-serif; }
@media (prefers-color-scheme: dark) { body { background: #111111; color: #eeeeee; } }
.wide { width: 1600px; height: 10px; }
.stack { position: relative; height: 60px; }
.stack p { position: absolute; top: 0; left: 0; margin: 0; }
.cut { width: 80px; overflow: hidden; white-space: nowrap; }
.faint { color: #bbbbbb; }
@media (prefers-color-scheme: dark) { .faint { color: #333333; } }
</style>
</head>
<body>
<main>
<h1>Self-test</h1>
<div class="wide"></div>
<div class="stack"><p>First text on top</p><p>Second text below</p></div>
<p class="cut">This sentence is cut without an ellipsis</p>
<p class="faint">Faint body text</p>
<img src="https://x.test/self-test.png" alt="" width="10" height="10">
</main>
</body>
</html>
`;

async function selfTest({ dist, out }) {
  let dir = dist;
  if (!dir) {
    dir = mkdtempSync(join(tmpdir(), 'layout-self-test-'));
    writeFileSync(join(dir, 'index.html'), SELF_TEST_PAGE);
  }
  try {
    const { findings } = await run({ dist: dir, out });
    const found = new Set(findings.map((f) => f.kind));
    const missing = SELF_TEST_KINDS.filter((k) => !found.has(k));
    for (const k of SELF_TEST_KINDS) console.log(`${found.has(k) ? 'found  ' : 'MISSING'} ${k}`);
    console.log(`report: ${out}`);
    return missing.length ? 1 : 0;
  } finally {
    if (!dist) rmSync(dir, { recursive: true, force: true });
  }
}

function parseArgs(argv) {
  const opts = { selfTest: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--self-test') opts.selfTest = true;
    else if (a === '--dist' || a === '--out') {
      if (!argv[i + 1]) throw new Error(`${a} needs a directory`);
      opts[a.slice(2)] = resolve(argv[++i]);
    } else throw new Error(`unknown argument ${a}`);
  }
  return opts;
}

async function main() {
  let opts;
  try {
    opts = parseArgs(process.argv.slice(2));
  } catch (e) {
    console.error(`layout: ${e.message}\nusage: node site/scripts/layout.mjs [--dist <dir>] [--out <dir>] [--self-test]`);
    return 2;
  }
  const out = opts.out ?? mkdtempSync(join(tmpdir(), 'layout-report-'));
  try {
    if (opts.selfTest) return await selfTest({ dist: opts.dist, out });
    const dist = opts.dist ?? resolve(process.env.SITE_DIST ?? join(HERE, '..', 'dist'));
    const { combos, findings } = await run({ dist, out });
    for (const f of findings) console.log(`${f.kind} ${f.file} ${f.width} ${f.theme}: ${f.message}`);
    console.log(`${combos} combinations, ${findings.length} findings`);
    console.log(`report: ${out}`);
    return findings.length ? 1 : 0;
  } catch (e) {
    console.error(`layout: ${e instanceof ChromeError ? '' : 'error: '}${e.message}`);
    return 2;
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = await main();
}
