#!/usr/bin/env node
// Responsive gate: renders the main fixture screens at three window sizes in headless Chrome and checks the
// DOM for cut text, overlapping controls and unintended horizontal scroll.
//
//   pnpm -C app/ui dev --port 5191 --strictPort
//   node tools/fidelity/responsive.js [--port 5191 | --url http://localhost:5191] [--evidence <dir>]
//                                     [--screens main-light,docs] [--sizes 1024x700,1600x1000]
//   node tools/fidelity/responsive.js --check [--evidence <dir>]
//   node tools/fidelity/responsive.js --self-test
//
// Same conventions as capture.js: headless Chrome (`CHROME_PATH`, default the macOS install) at device
// scale factor 1 over the DevTools protocol, page `/?fixture=<screen>&theme=<theme>[&lang=vi]`, waits for
// `html[data-fixture-ready]`, fonts, finite animations and two frames. Writes `<evidence>/<id>-<w>x<h>.png`
// per screen and size plus `<evidence>/REPORT.md`; exits 1 on any finding. Rules: see `pageChecks`.
// REPORT.md records the source hash of `compare.py --hash` (app/ui/src + locales). `--check` opens no
// browser: it reads the committed REPORT.md and exits 1 when it has findings or its hash differs from the
// current tree.
import { execFileSync, spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, '..', '..');
const DEFAULT_EVIDENCE = 'agents/planning/sendrook/phases/M4R-ui-redesign/evidence/responsive';
const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const READY_MS = 20000;

/** The screens of the gate: main light, dark and Vietnamese, then each main surface, sheet and popover. */
export const SCREENS = [
  { id: 'main-light', screen: 'main', theme: 'light', lang: 'en' },
  { id: 'main-dark', screen: 'main-dark', theme: 'dark', lang: 'en' },
  { id: 'main-vi', screen: 'main', theme: 'light', lang: 'vi' },
  { id: 'editor-details', screen: 'editor-details', theme: 'light', lang: 'en' },
  { id: 'auth-types', screen: 'auth-types', theme: 'light', lang: 'en' },
  { id: 'environments', screen: 'environments', theme: 'light', lang: 'en' },
  { id: 'settings', screen: 'settings', theme: 'light', lang: 'en' },
  { id: 'docs', screen: 'docs', theme: 'light', lang: 'en' },
  { id: 'console', screen: 'console', theme: 'light', lang: 'en' },
  { id: 'import', screen: 'import', theme: 'light', lang: 'en' },
  { id: 'cookies', screen: 'cookies', theme: 'light', lang: 'en' },
  { id: 'workspace-switch', screen: 'workspace-switch', theme: 'light', lang: 'en' },
  { id: 'history', screen: 'history', theme: 'light', lang: 'en' },
  { id: 'settings-data', screen: 'settings-data', theme: 'light', lang: 'en' },
  { id: 'save-to-collection', screen: 'save-to-collection', theme: 'light', lang: 'en' },
  { id: 'save-to-collection-vi', screen: 'save-to-collection', theme: 'light', lang: 'vi' },
  { id: 'drag-drop', screen: 'drag-drop', theme: 'light', lang: 'en' },
  { id: 'scripts-tests', screen: 'scripts-tests', theme: 'light', lang: 'en' },
  { id: 'workspace-trust', screen: 'workspace-trust', theme: 'light', lang: 'en' },
  { id: 'scripts-tests-fail', screen: 'scripts-tests-fail', theme: 'light', lang: 'en' },
  { id: 'runner', screen: 'runner', theme: 'light', lang: 'en' },
  { id: 'runner-vi', screen: 'runner', theme: 'light', lang: 'vi' },
  { id: 'settings-privacy', screen: 'settings-privacy', theme: 'light', lang: 'en' },
  { id: 'loadtest', screen: 'loadtest', theme: 'light', lang: 'en' },
  { id: 'loadtest-vi', screen: 'loadtest', theme: 'light', lang: 'vi' },
  { id: 'monitor-sheet', screen: 'monitor-sheet', theme: 'light', lang: 'en' },
  { id: 'loadtest-save', screen: 'loadtest-save', theme: 'light', lang: 'en' },
  { id: 'monitor-runs', screen: 'monitor-runs', theme: 'light', lang: 'en' },
  { id: 'monitor-runs-vi', screen: 'monitor-runs', theme: 'light', lang: 'vi' },
  { id: 'run-record', screen: 'run-record', theme: 'light', lang: 'en' },
  { id: 'run-record-vi', screen: 'run-record', theme: 'light', lang: 'vi' },
  { id: 'graphql', screen: 'graphql', theme: 'light', lang: 'en' },
  { id: 'graphql-vi', screen: 'graphql', theme: 'light', lang: 'vi' },
  { id: 'realtime', screen: 'realtime', theme: 'light', lang: 'en' },
  { id: 'realtime-vi', screen: 'realtime', theme: 'light', lang: 'vi' },
  { id: 'grpc', screen: 'grpc', theme: 'light', lang: 'en' },
  { id: 'grpc-vi', screen: 'grpc', theme: 'light', lang: 'vi' },
  { id: 'mcp', screen: 'mcp', theme: 'light', lang: 'en' },
  { id: 'mcp-vi', screen: 'mcp', theme: 'light', lang: 'vi' },
  { id: 'realtime-sio', screen: 'realtime-sio', theme: 'light', lang: 'en' },
  { id: 'realtime-sio-vi', screen: 'realtime-sio', theme: 'light', lang: 'vi' },
  { id: 'graphql-subscribe', screen: 'graphql-subscribe', theme: 'light', lang: 'en' },
  { id: 'graphql-subscribe-vi', screen: 'graphql-subscribe', theme: 'light', lang: 'vi' },
  { id: 'realtime-mqtt', screen: 'realtime-mqtt', theme: 'light', lang: 'en' },
  { id: 'realtime-mqtt-vi', screen: 'realtime-mqtt', theme: 'light', lang: 'vi' },
  { id: 'soap', screen: 'soap', theme: 'light', lang: 'en' },
  { id: 'soap-vi', screen: 'soap', theme: 'light', lang: 'vi' },
  { id: 'apidesign', screen: 'apidesign', theme: 'light', lang: 'en' },
  { id: 'apidesign-vi', screen: 'apidesign', theme: 'light', lang: 'vi' },
  { id: 'apidesign-docs', screen: 'apidesign-docs', theme: 'light', lang: 'en' },
  { id: 'apidesign-sync', screen: 'apidesign-sync', theme: 'light', lang: 'en' },
  { id: 'apidesign-sync-vi', screen: 'apidesign-sync', theme: 'light', lang: 'vi' },
  { id: 'apidesign-name', screen: 'apidesign-name', theme: 'light', lang: 'en' },
  { id: 'apidesign-name-vi', screen: 'apidesign-name', theme: 'light', lang: 'vi' },
  { id: 'apidesign-delete', screen: 'apidesign-delete', theme: 'light', lang: 'en' },
  { id: 'apidesign-delete-vi', screen: 'apidesign-delete', theme: 'light', lang: 'vi' },
  { id: 'apidesign-mock', screen: 'apidesign-mock', theme: 'light', lang: 'en' },
  { id: 'apidesign-mock-vi', screen: 'apidesign-mock', theme: 'light', lang: 'vi' },
  { id: 'git', screen: 'git', theme: 'light', lang: 'en' },
  { id: 'git-vi', screen: 'git', theme: 'light', lang: 'vi' },
  { id: 'git-diff', screen: 'git-diff', theme: 'light', lang: 'en' },
  { id: 'git-branch', screen: 'git-branch', theme: 'light', lang: 'en' },
  { id: 'git-branch-vi', screen: 'git-branch', theme: 'light', lang: 'vi' },
  { id: 'extensions', screen: 'extensions', theme: 'light', lang: 'en' },
  { id: 'extensions-vi', screen: 'extensions', theme: 'light', lang: 'vi' },
  { id: 'extensions-preview', screen: 'extensions-preview', theme: 'light', lang: 'en' },
  { id: 'extensions-preview-vi', screen: 'extensions-preview', theme: 'light', lang: 'vi' },
  { id: 'extensions-template', screen: 'extensions-template', theme: 'light', lang: 'en' },
  { id: 'extensions-template-vi', screen: 'extensions-template', theme: 'light', lang: 'vi' },
  { id: 'extensions-no-plugins', screen: 'extensions-no-plugins', theme: 'light', lang: 'en' },
  { id: 'extensions-no-plugins-vi', screen: 'extensions-no-plugins', theme: 'light', lang: 'vi' },
  { id: 'auth-plugin-missing', screen: 'auth-plugin-missing', theme: 'light', lang: 'en' },
  { id: 'auth-plugin-missing-vi', screen: 'auth-plugin-missing', theme: 'light', lang: 'vi' },
  { id: 'assistant', screen: 'assistant', theme: 'light', lang: 'en' },
  { id: 'assistant-vi', screen: 'assistant', theme: 'light', lang: 'vi' },
  { id: 'assistant-checks', screen: 'assistant-checks', theme: 'light', lang: 'en' },
  { id: 'assistant-checks-vi', screen: 'assistant-checks', theme: 'light', lang: 'vi' },
  { id: 'assistant-off', screen: 'assistant-off', theme: 'light', lang: 'en' },
  { id: 'assistant-off-vi', screen: 'assistant-off', theme: 'light', lang: 'vi' },
  { id: 'assistant-agent', screen: 'assistant-agent', theme: 'light', lang: 'en' },
  { id: 'assistant-agent-vi', screen: 'assistant-agent', theme: 'light', lang: 'vi' },
  { id: 'assistant-agent-review', screen: 'assistant-agent-review', theme: 'light', lang: 'en' },
  { id: 'assistant-agent-review-vi', screen: 'assistant-agent-review', theme: 'light', lang: 'vi' },
  { id: 'settings-assistant', screen: 'settings-assistant', theme: 'light', lang: 'en' },
  { id: 'settings-assistant-vi', screen: 'settings-assistant', theme: 'light', lang: 'vi' },
  { id: 'mcp-activity', screen: 'mcp-activity', theme: 'light', lang: 'en' },
  { id: 'mcp-activity-vi', screen: 'mcp-activity', theme: 'light', lang: 'vi' },
  { id: 'mcp-ask', screen: 'mcp-ask', theme: 'light', lang: 'en' },
  { id: 'mcp-ask-vi', screen: 'mcp-ask', theme: 'light', lang: 'vi' },
  { id: 'update', screen: 'update', theme: 'light', lang: 'en' },
  { id: 'update-vi', screen: 'update', theme: 'light', lang: 'vi' },
];
export const SIZES = [
  [1024, 700],
  [1285, 810],
  [1600, 1000],
];

/**
 * Runs in the page; returns `[{kind, selector, detail}]`.
 *
 * - `clip`: a visible text node (outside `select`, `script`, `style`, `svg`, `textarea`) whose glyphs reach
 *   past the box of an ancestor that clips it horizontally (`overflow-x` not `visible`, honouring containing
 *   blocks of absolute and fixed boxes), or past the window when the document does not scroll. Ellipsis is
 *   fine: an ancestor with `text-overflow: ellipsis` that is a block container (not a flex or grid box, whose
 *   text sits in an anonymous item that draws no ellipsis) and holds the text on its own lines (only inline
 *   boxes between, or an atomic inline such as `inline-flex` that the ellipsis hides whole) narrows the text
 *   to its box. Exempt, as overflow there is reachable: text inside an intentional horizontal scroller
 *   (`INTENTIONAL_HSCROLL`: code editor, `pre`, wide tables, `[data-hscroll]`), and a text field's value
 *   mirrored over the field (the clipping element is a sibling of an `input` or `textarea` overlapping it),
 *   which scrolls with the caret. Any other scroller counts as a clip, because a label cut at a scroller's
 *   edge is still cut mid-word. Visually hidden text (`clip` or `clip-path` on the way, or a clipping box
 *   under 2 px) is skipped.
 * - `overlap`: two visible interactive elements (`button`, `a[href]`, `input`, `select`, `textarea`,
 *   `[contenteditable]`, `[tabindex]` ≥ 0, control roles), neither inside the other, whose boxes (cut to
 *   their clipping ancestors) intersect by more than 2 px both ways, in the same layer (popups: `[popover]`,
 *   menu/listbox/dialog/tooltip roles, `position: fixed`; a floating panel, `.float-panel`, which covers the
 *   window content under it by design), with one of the two on top at the middle of the
 *   intersection. While an `aria-modal` dialog is open only the controls of the topmost one count.
 * - `hscroll`: the document scrolls sideways, or a visible `overflow-x: auto|scroll` element outside
 *   `INTENTIONAL_HSCROLL` is wider inside than its box (more than 1 px).
 */
function pageChecks() {
  const INTENTIONAL_HSCROLL = '.cm-scroller, pre, .data-table-scroll, [data-hscroll]';
  const INTERACTIVE = [
    'button', 'a[href]', 'input:not([type="hidden"])', 'select', 'textarea', '[contenteditable=""]',
    '[contenteditable="true"]', '[tabindex]:not([tabindex^="-"])', '[role="button"]', '[role="tab"]',
    '[role="link"]', '[role="menuitem"]', '[role="checkbox"]', '[role="radio"]', '[role="switch"]',
    '[role="option"]', '[role="combobox"]', '[role="textbox"]',
  ].join(',');
  const LAYER = '[popover], [role="menu"], [role="listbox"], [role="dialog"], [role="alertdialog"], [role="tooltip"], .float-panel';
  const styles = new Map();
  const css = (el) => {
    let s = styles.get(el);
    if (!s) styles.set(el, (s = getComputedStyle(el)));
    return s;
  };
  const vw = document.documentElement.clientWidth;
  const vh = document.documentElement.clientHeight;
  const scroller = document.scrollingElement ?? document.documentElement;
  const docScrolls = scroller.scrollWidth > scroller.clientWidth + 1;

  const selector = (el) => {
    const parts = [];
    for (let e = el, i = 0; e && e.nodeType === 1 && i < 4; e = e.parentElement, i++) {
      let s = e.tagName.toLowerCase();
      const tid = e.getAttribute('data-testid');
      if (tid) {
        parts.unshift(`${s}[data-testid="${tid}"]`);
        break;
      }
      if (e.id) s += `#${e.id}`;
      const cls = [...e.classList].filter((c) => !c.startsWith('svelte-')).slice(0, 2);
      if (cls.length) s += `.${cls.join('.')}`;
      const label = e.getAttribute('aria-label');
      if (label && i === 0) s += `[aria-label="${label}"]`;
      parts.unshift(s);
    }
    return parts.join(' > ');
  };
  const clipsX = (s) => s.overflowX !== 'visible';
  const isScroll = (s) => s.overflowX === 'auto' || s.overflowX === 'scroll';
  const hidden = (el) => {
    if (css(el).visibility !== 'visible') return true;
    for (let e = el; e; e = e.parentElement) if (css(e).opacity === '0' || css(e).display === 'none') return true;
    return false;
  };
  const visuallyHidden = (el) => {
    for (let e = el; e; e = e.parentElement) {
      const s = css(e);
      if (s.clip !== 'auto' || s.clipPath !== 'none') return true;
    }
    return false;
  };
  const makesCB = (s, pos) =>
    s.transform !== 'none' || s.filter !== 'none' || s.perspective !== 'none' || /paint|layout|strict|content/.test(s.contain) ||
    (pos === 'absolute' && s.position !== 'static');
  /** Ancestors of `node` (from its parent) whose overflow clips its box; `pos` is the box's position. */
  const clippers = (node, pos) => {
    const out = [];
    let need = pos === 'absolute' || pos === 'fixed' ? pos : 'static';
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
    const top = r.top + el.clientTop;
    return { left, right: left + el.clientWidth, top, bottom: top + el.clientHeight };
  };
  const findings = [];

  /** `a` mirrors a text field's value: a sibling of an `input` or `textarea` drawn over it. */
  const mirrorsField = (a, box) =>
    [...(a.parentElement?.children ?? [])].some((f) => {
      if (f === a || !f.matches('input, textarea')) return false;
      const r = f.getBoundingClientRect();
      return Math.min(r.right, box.right) - Math.max(r.left, box.left) > 0 && Math.min(r.bottom, box.bottom) - Math.max(r.top, box.top) > 0;
    });
  const BLOCK_CONTAINER = /^(block|inline-block|flow-root|list-item|table-cell|table-caption)$/;
  /** Whether `a` draws an ellipsis for text whose parent is `parent`: `a` is a block container with
   *  `text-overflow: ellipsis` and the text is on its lines (inline boxes only above the topmost atomic inline). */
  const ellipsizes = (a, parent) => {
    const s = css(a);
    if (s.textOverflow !== 'ellipsis' || !BLOCK_CONTAINER.test(s.display)) return false;
    const between = [];
    for (let e = parent; e && e !== a; e = e.parentElement) between.push(e);
    let k = -1;
    between.forEach((e, i) => {
      if (css(e).display.startsWith('inline-')) k = i;
    });
    return between.slice(k + 1).every((e) => ['inline', 'contents'].includes(css(e).display));
  };
  // Cut text.
  const clipped = new Set();
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let t = walker.nextNode(); t; t = walker.nextNode()) {
    const parent = t.parentElement;
    if (!parent || !t.data.trim() || clipped.has(parent)) continue;
    if (parent.closest('select, script, style, svg, textarea, noscript, template')) continue;
    if (hidden(parent) || visuallyHidden(parent)) continue;
    const range = document.createRange();
    range.selectNodeContents(t);
    const rects = [...range.getClientRects()].filter((r) => r.width > 0 && r.height > 0);
    if (!rects.length) continue;
    let left = Math.min(...rects.map((r) => r.left));
    let right = Math.max(...rects.map((r) => r.right));
    let by = null;
    for (const a of clippers(t, 'static')) {
      const box = padBox(a);
      if (a.matches(INTENTIONAL_HSCROLL) || box.right - box.left < 2 || mirrorsField(a, box)) {
        by = 'exempt';
        break;
      }
      if (right <= box.right + 1 && left >= box.left - 1) continue;
      if (ellipsizes(a, parent)) {
        left = Math.max(left, box.left);
        right = Math.min(right, box.right);
        continue;
      }
      by = a;
      break;
    }
    if (by === null && !docScrolls && (right > vw + 1 || left < -1)) by = 'the window';
    if (by && by !== 'exempt') {
      clipped.add(parent);
      const text = t.data.trim().replace(/\s+/g, ' ');
      findings.push({
        kind: 'clip',
        selector: selector(parent),
        detail: `"${text.length > 40 ? `${text.slice(0, 40)}…` : text}" cut by ${typeof by === 'string' ? by : selector(by)}`,
      });
    }
  }

  // Overlapping controls.
  const modals = [...document.querySelectorAll('[aria-modal="true"]')].filter((m) => !hidden(m) && m.getClientRects().length);
  const scope = modals.at(-1) ?? document.body;
  const controls = [];
  for (const el of scope.querySelectorAll(INTERACTIVE)) {
    if (hidden(el) || visuallyHidden(el)) continue;
    const r = el.getBoundingClientRect();
    let box = { left: Math.max(r.left, 0), top: Math.max(r.top, 0), right: Math.min(r.right, vw), bottom: Math.min(r.bottom, vh) };
    for (const a of clippers(el, css(el).position)) {
      const c = padBox(a);
      box = { left: Math.max(box.left, c.left), top: Math.max(box.top, c.top), right: Math.min(box.right, c.right), bottom: Math.min(box.bottom, c.bottom) };
    }
    if (box.right - box.left <= 0 || box.bottom - box.top <= 0) continue;
    const layer = el.closest(LAYER) ?? [...ancestors(el)].find((a) => css(a).position === 'fixed') ?? null;
    controls.push({ el, box, layer });
  }
  function* ancestors(el) {
    for (let a = el; a; a = a.parentElement) yield a;
  }
  for (let i = 0; i < controls.length; i++) {
    for (let j = i + 1; j < controls.length; j++) {
      const a = controls[i];
      const b = controls[j];
      if (a.layer !== b.layer || a.el.contains(b.el) || b.el.contains(a.el)) continue;
      const w = Math.min(a.box.right, b.box.right) - Math.max(a.box.left, b.box.left);
      const h = Math.min(a.box.bottom, b.box.bottom) - Math.max(a.box.top, b.box.top);
      if (w <= 2 || h <= 2) continue;
      const top = document.elementFromPoint(Math.max(a.box.left, b.box.left) + w / 2, Math.max(a.box.top, b.box.top) + h / 2);
      if (!top || !(a.el.contains(top) || b.el.contains(top))) continue;
      findings.push({
        kind: 'overlap',
        selector: `${selector(a.el)} ⨯ ${selector(b.el)}`,
        detail: `${Math.round(w)}×${Math.round(h)} px`,
      });
    }
  }

  // Horizontal scroll.
  if (docScrolls) {
    findings.push({ kind: 'hscroll', selector: 'document', detail: `${scroller.scrollWidth} px wide in ${scroller.clientWidth} px` });
  }
  for (const el of document.body.querySelectorAll('*')) {
    const s = css(el);
    if (!isScroll(s) || el.clientWidth === 0 || el.scrollWidth <= el.clientWidth + 1) continue;
    if (el.matches(INTENTIONAL_HSCROLL) || hidden(el)) continue;
    findings.push({ kind: 'hscroll', selector: selector(el), detail: `${el.scrollWidth} px wide in ${el.clientWidth} px` });
  }
  return findings;
}

/** Starts headless Chrome; resolves its browser DevTools websocket URL. */
function launch(profile) {
  const proc = spawn(
    CHROME,
    ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--hide-scrollbars',
      '--force-device-scale-factor=1', '--disable-gpu', '--no-first-run', '--no-default-browser-check', 'about:blank'],
    { stdio: ['ignore', 'ignore', 'pipe'] },
  );
  return new Promise((resolveUrl, reject) => {
    let log = '';
    const onData = (chunk) => {
      log += chunk;
      const m = log.match(/DevTools listening on (ws:\/\/\S+)/);
      if (m) {
        proc.stderr.off('data', onData);
        proc.stderr.resume();
        resolveUrl({ proc, url: m[1] });
      }
    };
    proc.stderr.setEncoding('utf8').on('data', onData);
    proc.once('error', reject);
    proc.once('exit', () => reject(new Error(`Chrome exited before DevTools was ready:\n${log}`)));
  });
}

/** A minimal DevTools protocol client over one websocket (flattened target sessions). */
async function connect(url) {
  const ws = new WebSocket(url);
  await new Promise((ok, fail) => ((ws.onopen = ok), (ws.onerror = fail)));
  let next = 0;
  const pending = new Map();
  ws.onmessage = (e) => {
    const msg = JSON.parse(e.data);
    const p = msg.id !== undefined && pending.get(msg.id);
    if (!p) return;
    pending.delete(msg.id);
    if (msg.error) p.reject(new Error(`${p.method}: ${msg.error.message}`));
    else p.resolve(msg.result);
  };
  const send = (method, params = {}, sessionId) =>
    new Promise((ok, fail) => {
      const id = ++next;
      pending.set(id, { resolve: ok, reject: fail, method });
      ws.send(JSON.stringify({ id, method, params, sessionId }));
    });
  return { send, close: () => ws.close() };
}

/** Runs `fn(page)` with one headless Chrome tab. */
async function withPage(fn) {
  const profile = mkdtempSync(join(tmpdir(), 'responsive-chrome-'));
  const { proc, url } = await launch(profile);
  const cdp = await connect(url);
  try {
    const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    const send = (method, params) => cdp.send(method, params, sessionId);
    const evaluate = async (expression) => {
      const { result, exceptionDetails } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
      if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
      return result.value;
    };
    // A headless page has no focus, and the app paints an unfocused window as inactive.
    await send('Emulation.setFocusEmulationEnabled', { enabled: true });
    return await fn({ send, evaluate });
  } finally {
    const exited = proc.exitCode === null ? new Promise((r) => proc.once('exit', r)) : null;
    await cdp.send('Browser.close').catch(() => {});
    cdp.close();
    proc.kill();
    await exited;
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
  }
}

const SETTLE = `document.fonts.ready
  .then(() => Promise.all(document.getAnimations()
    .filter((a) => Number.isFinite(a.effect?.getComputedTiming().endTime))
    .map((a) => a.finished.catch(() => {}))))
  .then(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(true)))))`;

/** The current source hash, as `compare.py --hash` computes it for the fidelity captures. */
function srcHash() {
  return execFileSync('python3', [join(HERE, 'compare.py'), '--hash'], { cwd: ROOT, encoding: 'utf8' }).trim();
}

/** Checks every screen at every size; writes the screenshots and REPORT.md; returns the findings. */
export async function run({ base = 'http://localhost:5191', evidence = DEFAULT_EVIDENCE, screens, sizes = SIZES } = {}) {
  const hash = srcHash();
  const out = resolve(ROOT, evidence);
  mkdirSync(out, { recursive: true });
  const selected = SCREENS.filter((s) => !screens?.length || screens.includes(s.id));
  const rows = [];
  const findings = [];
  await withPage(async ({ send, evaluate }) => {
    for (const s of selected) {
      for (const [width, height] of sizes) {
        const lang = s.lang === 'en' ? '' : `&lang=${s.lang}`;
        const url = `${base}/?fixture=${s.screen}&theme=${s.theme}${lang}`;
        await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
        await send('Page.navigate', { url });
        const until = Date.now() + READY_MS;
        while (!(await evaluate(`document.documentElement.hasAttribute('data-fixture-ready')`))) {
          if (Date.now() > until) throw new Error(`${s.id} ${width}x${height}: html[data-fixture-ready] not set after ${READY_MS} ms (${url})`);
          await new Promise((r) => setTimeout(r, 50));
        }
        await evaluate(SETTLE);
        const found = await evaluate(`(${pageChecks})()`);
        const png = `${s.id}-${width}x${height}.png`;
        const { data } = await send('Page.captureScreenshot', { format: 'png' });
        writeFileSync(join(out, png), Buffer.from(data, 'base64'));
        rows.push({ id: s.id, size: `${width}×${height}`, png, count: found.length });
        for (const f of found) findings.push({ screen: s.id, size: `${width}×${height}`, ...f });
      }
    }
  });
  const cell = (v) => String(v).replaceAll('|', '\\|');
  const report = [
    '# Responsive gate',
    '',
    `\`node tools/fidelity/responsive.js\`, headless Chrome at device scale factor 1, ${new Date().toISOString().slice(0, 10)}.`,
    'Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),',
    'overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).',
    `Source hash (\`compare.py --hash\`, app/ui/src + locales): src_hash \`${hash}\``,
    '',
    `**${findings.length ? `FAIL: ${findings.length} finding(s)` : 'PASS'}**`,
    '',
    '| screen | size | findings | capture |',
    '|---|---|---|---|',
    ...rows.map((r) => `| ${r.id} | ${r.size} | ${r.count} | [${r.png}](${r.png}) |`),
    '',
    ...(findings.length
      ? ['## Findings', '', '| screen | size | kind | selector | detail |', '|---|---|---|---|---|',
        ...findings.map((f) => `| ${f.screen} | ${f.size} | ${f.kind} | \`${cell(f.selector)}\` | ${cell(f.detail)} |`), '']
      : []),
  ].join('\n');
  writeFileSync(join(out, 'REPORT.md'), report);
  const path = join(out, 'REPORT.md');
  return { findings, report: out.startsWith(ROOT) ? relative(ROOT, path) : path };
}

/** Problems of a committed REPORT.md against the current source hash; empty when it is a clean, current pass. */
export function checkReport(report, currentHash) {
  if (report === null) return ['no REPORT.md'];
  const problems = [];
  const hash = report.match(/src_hash `([0-9a-f]{64})`/)?.[1];
  if (!hash) problems.push('REPORT.md records no src_hash');
  else if (hash !== currentHash) problems.push(`REPORT.md src_hash ${hash} differs from the current tree ${currentHash}`);
  const rows = [...report.matchAll(/^\| [^|]+ \| \d+×\d+ \| (\d+) \|/gm)];
  if (!rows.length) problems.push('REPORT.md lists no screen');
  const found = rows.reduce((n, r) => n + Number(r[1]), 0);
  if (found || !/^\*\*PASS\*\*$/m.test(report) || /^## Findings$/m.test(report)) {
    problems.push(`REPORT.md has findings (${found} in the screen table)`);
  }
  return problems;
}

/** `--check`: verdict of the committed report without a browser; returns the exit code. */
function check({ evidence = DEFAULT_EVIDENCE } = {}) {
  const path = join(resolve(ROOT, evidence), 'REPORT.md');
  let report = null;
  try {
    report = readFileSync(path, 'utf8');
  } catch {}
  const problems = checkReport(report, srcHash());
  for (const p of problems) console.error(p);
  console.log(problems.length ? `FAIL, see ${relative(ROOT, path)}` : `PASS (committed report, current source), ${relative(ROOT, path)}`);
  return problems.length ? 1 : 0;
}

/** A page with one cut label, one overlapping pair, one scrolling pane, a document wider than the window,
 *  and clean controls for each check (ellipsis, wrapping, code, visually hidden text, touching and nested
 *  controls, a menu over a control, a modal over the page). */
const SELF_TEST_PAGE = `<!doctype html><html><head><style>
  body { margin: 0; font: 13px sans-serif; }
  .row { display: flex; gap: 8px; margin: 8px; }
  .box { width: 80px; overflow: hidden; white-space: nowrap; }
  .ell { width: 80px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .flex { display: flex; }
  .field { position: relative; width: 80px; }
  .field input { width: 80px; box-sizing: border-box; }
  .mirror { position: absolute; inset: 2px; overflow: hidden; white-space: nowrap; pointer-events: none; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
  pre { width: 80px; overflow: auto; margin: 0; }
  .pane { width: 100px; height: 40px; overflow: auto; }
  .wide { width: 2000px; height: 1px; }
  button { width: 60px; height: 24px; }
  .menu { position: fixed; top: 200px; left: 8px; background: white; }
  .seg button + button { margin-left: -1px; }
</style></head><body>
  <div class="row"><div class="box" data-testid="bad-clip">A label far too long for its box</div>
    <div class="ell" data-testid="ok-ellipsis">A label far too long for its box</div>
    <div style="width: 80px" data-testid="ok-wrap">A label that wraps onto a few lines</div>
    <span class="sr" data-testid="ok-sr">Visually hidden but read by assistive tech</span>
    <pre data-testid="ok-code">const aVeryLongLineOfCode = fetch(url);</pre></div>
  <div class="row"><button class="ell flex" data-testid="bad-flex-ellipsis">Flex boxes draw no ellipsis</button>
    <div class="ell" data-testid="ok-atomic">Item <span style="display: inline-flex; gap: 4px"><span>one count</span><span>two counts</span></span></div>
    <div class="field"><input value="{{a very long template value}}"><span class="mirror" aria-hidden="true">{{a very long template value}}</span></div></div>
  <div class="row"><button data-testid="bad-a">One</button><button data-testid="bad-b" style="margin-left: -30px">Two</button></div>
  <div class="row seg"><button data-testid="ok-seg-a">A</button><button data-testid="ok-seg-b">B</button></div>
  <div class="row"><div role="tab" tabindex="0" style="width: 120px"><button data-testid="ok-nested">x</button> Tab</div></div>
  <div class="row" style="position: absolute; top: 200px; left: 8px"><button data-testid="ok-under-menu">Under</button></div>
  <div class="menu" role="menu"><div role="menuitem" tabindex="-1" style="width: 80px; height: 24px">Item</div></div>
  <div class="pane" data-testid="bad-pane"><div style="width: 300px; height: 1px"></div></div>
  <div class="wide"></div>
</body></html>`;

/** `--check` verdicts over sample reports: clean and current passes; findings, a stale or a missing hash fail. */
function checkSelfTest() {
  const cur = 'a'.repeat(64);
  const old = 'b'.repeat(64);
  const report = (hash, count) => [
    '# Responsive gate', '',
    ...(hash ? [`Source hash (\`compare.py --hash\`, app/ui/src + locales): src_hash \`${hash}\``] : []), '',
    count ? `**FAIL: ${count} finding(s)**` : '**PASS**', '',
    '| screen | size | findings | capture |', '|---|---|---|---|',
    '| main-light | 1024×700 | 0 | [a.png](a.png) |',
    `| docs-light | 1600×1000 | ${count} | [b.png](b.png) |`, '',
    ...(count ? ['## Findings', '', '| screen | size | kind | selector | detail |', '|---|---|---|---|---|',
      '| docs-light | 1600×1000 | clip | `div` | cut |', ''] : []),
  ].join('\n');
  const cases = [
    ['clean, current', report(cur, 0), true],
    ['findings', report(cur, 1), false],
    ['stale src_hash', report(old, 0), false],
    ['no src_hash', report(null, 0), false],
    ['no report', null, false],
  ];
  return cases
    .filter(([, r, ok]) => (checkReport(r, cur).length === 0) !== ok)
    .map(([name, r]) => `--check ${name}: got ${JSON.stringify(checkReport(r, cur))}`);
}

async function selfTest() {
  const checkErrors = checkSelfTest();
  const found = await withPage(async ({ send, evaluate }) => {
    await send('Emulation.setDeviceMetricsOverride', { width: 800, height: 600, deviceScaleFactor: 1, mobile: false });
    await send('Page.navigate', { url: `data:text/html;base64,${Buffer.from(SELF_TEST_PAGE).toString('base64')}` });
    await evaluate(SETTLE);
    const page = await evaluate(`(${pageChecks})()`);
    // A modal hides the overlap behind it, and only its own controls count.
    await evaluate(`(() => {
      const d = document.createElement('div');
      d.setAttribute('role', 'dialog');
      d.setAttribute('aria-modal', 'true');
      d.style.cssText = 'position: fixed; inset: 0; background: white';
      d.innerHTML = '<button data-testid="ok-modal-a">Yes</button> <button data-testid="ok-modal-b">No</button>';
      document.body.append(d);
    })()`);
    const modal = (await evaluate(`(${pageChecks})()`)).filter((f) => f.kind === 'overlap');
    return { page, modal };
  });
  const got = found.page.map((f) => `${f.kind} ${f.selector}`).sort();
  const want = [
    'clip button[data-testid="bad-flex-ellipsis"]',
    'clip div[data-testid="bad-clip"]',
    'hscroll div[data-testid="bad-pane"]',
    'hscroll document',
    'overlap button[data-testid="bad-a"] ⨯ button[data-testid="bad-b"]',
  ];
  const errors = [...checkErrors];
  if (JSON.stringify(got) !== JSON.stringify(want)) {
    errors.push(`page findings\n  want: ${want.join('\n        ')}\n  got:  ${got.join('\n        ')}`);
  }
  if (found.modal.length) errors.push(`overlap behind an open modal: ${found.modal.map((f) => f.selector).join(', ')}`);
  if (errors.length) {
    console.error(`responsive self-test FAILED\n${errors.join('\n')}`);
    return 1;
  }
  console.log(`responsive self-test ok: ${want.length} deliberate faults found, clean controls quiet, --check verdicts right`);
  return 0;
}

function parseArgs(argv) {
  const opts = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const value = () => {
      if (i + 1 >= argv.length) throw new Error(`${a} needs a value`);
      return argv[++i];
    };
    if (a === '--self-test') opts.selfTest = true;
    else if (a === '--check') opts.check = true;
    else if (a === '--port') opts.base = `http://localhost:${Number(value())}`;
    else if (a === '--url') opts.base = value().replace(/\/+$/, '');
    else if (a === '--evidence') opts.evidence = value();
    else if (a === '--screens') opts.screens = value().split(',');
    else if (a === '--sizes') opts.sizes = value().split(',').map((s) => s.split('x').map(Number));
    else throw new Error(`unknown option ${a}`);
  }
  return opts;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const opts = parseArgs(process.argv.slice(2));
  if (opts.selfTest) process.exit(await selfTest());
  if (opts.check) process.exit(check(opts));
  const unknown = opts.screens?.filter((id) => !SCREENS.some((s) => s.id === id)) ?? [];
  if (unknown.length) throw new Error(`unknown screen(s) ${unknown.join(', ')}; known: ${SCREENS.map((s) => s.id).join(', ')}`);
  const { findings, report } = await run(opts);
  for (const f of findings) console.log(`${f.screen} · ${f.size} · ${f.kind} · ${f.selector} · ${f.detail}`);
  console.log(findings.length ? `FAIL: ${findings.length} finding(s), see ${report}` : `PASS, see ${report}`);
  process.exit(findings.length ? 1 : 0);
}
