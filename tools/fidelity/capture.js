// Captures the fixture screens for the mockup fidelity gate (tools/fidelity/compare.py).
//
// Usage, from omp eval (JS, Bun) with the dev server running:
//   pnpm -C app/ui dev --port 5191 --strictPort
//   const { capture } = await import('<repo>/tools/fidelity/capture.js');
//   await capture({ screens: ['main', 'palette'] }); // omit `screens` for every pair
//   python3 tools/fidelity/compare.py --screens main,palette
//
// `evidence` (absolute, or relative to the repository) picks another evidence directory; pass the same
// directory to `compare.py --evidence`.
//
// The artboards are headless Chrome renders, so the captures are too: it starts headless Chrome at device
// scale factor 1 (`CHROME_PATH` or the macOS default install) and drives it over the DevTools protocol.
// For each pair of tools/fidelity/screens.json (filtered by fixture screen) it opens
// `/?fixture=<screen>&theme=<theme>&lang=<lang>` at a viewport the size of the artboard window
// (`compare.py --frame <id>`), waits for `html[data-fixture-ready]`, fonts, finite animations and two
// frames, then writes <evidence>/app/<id>.png and <id>.json (`src_hash` from `compare.py --hash`).
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, '..', '..');
const DEFAULT_EVIDENCE = 'agents/planning/sendrook/phases/M4R-ui-redesign/evidence/fidelity';
const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const READY_MS = 20000;

function compare(...args) {
  const run = Bun.spawnSync(['python3', join(HERE, 'compare.py'), ...args], { cwd: ROOT });
  if (run.exitCode !== 0) throw new Error(`compare.py ${args.join(' ')}: ${run.stderr.toString()}`);
  return run.stdout.toString().trim();
}

/** Starts headless Chrome; resolves its browser DevTools websocket URL. */
async function launch(profile) {
  const proc = Bun.spawn(
    [CHROME, '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--hide-scrollbars',
      '--force-device-scale-factor=1', '--disable-gpu', '--no-first-run', '--no-default-browser-check', 'about:blank'],
    { stdout: 'ignore', stderr: 'pipe' },
  );
  const reader = proc.stderr.getReader();
  const decoder = new TextDecoder();
  let log = '';
  for (;;) {
    const { value, done } = await reader.read();
    if (done) throw new Error(`Chrome exited before DevTools was ready:\n${log}`);
    log += decoder.decode(value);
    const m = log.match(/DevTools listening on (ws:\/\/\S+)/);
    if (m) {
      reader.releaseLock();
      return { proc, url: m[1] };
    }
  }
}

/** A minimal DevTools protocol client over one websocket (flattened target sessions). */
async function connect(url) {
  const ws = new WebSocket(url);
  await new Promise((resolve, reject) => ((ws.onopen = resolve), (ws.onerror = reject)));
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
    new Promise((resolve, reject) => {
      const id = ++next;
      pending.set(id, { resolve, reject, method });
      ws.send(JSON.stringify({ id, method, params, sessionId }));
    });
  return { send, close: () => ws.close() };
}

/** Captures every selected pair; returns their ids. */
export async function capture({ screens, port = 5191, evidence = DEFAULT_EVIDENCE } = {}) {
  const out = join(resolve(ROOT, evidence), 'app');
  const pairs = JSON.parse(readFileSync(join(HERE, 'screens.json'), 'utf8')).filter(
    (p) => !screens?.length || screens.includes(p.screen),
  );
  const srcHash = compare('--hash');
  mkdirSync(out, { recursive: true });
  const profile = mkdtempSync(join(tmpdir(), 'fidelity-chrome-'));
  const { proc, url: wsUrl } = await launch(profile);
  const cdp = await connect(wsUrl);
  const done = [];
  try {
    const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    const page = (method, params) => cdp.send(method, params, sessionId);
    const evaluate = async (expression) =>
      (await page('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })).result.value;
    // A headless page has no focus, and the app paints an unfocused window as inactive.
    await page('Emulation.setFocusEmulationEnabled', { enabled: true });
    for (const pair of pairs) {
      const [width, height] = compare('--frame', pair.id).split('x').map(Number);
      const url = `http://localhost:${port}/?fixture=${pair.screen}&theme=${pair.theme}&lang=${pair.lang}`;
      await page('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
      await page('Page.navigate', { url });
      const until = Date.now() + READY_MS;
      while (!(await evaluate(`document.documentElement.hasAttribute('data-fixture-ready')`))) {
        if (Date.now() > until) throw new Error(`${pair.id}: html[data-fixture-ready] not set after ${READY_MS} ms`);
        await Bun.sleep(50);
      }
      // Fonts, then every finite animation or transition (a window fading in), then two frames.
      await evaluate(
        `document.fonts.ready
          .then(() => Promise.all(document.getAnimations()
            .filter((a) => Number.isFinite(a.effect?.getComputedTiming().endTime))
            .map((a) => a.finished.catch(() => {}))))
          .then(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(true)))))`,
      );
      const { data } = await page('Page.captureScreenshot', { format: 'png' });
      writeFileSync(join(out, `${pair.id}.png`), Buffer.from(data, 'base64'));
      const sidecar = { id: pair.id, url, viewport: { width, height }, src_hash: srcHash };
      writeFileSync(join(out, `${pair.id}.json`), JSON.stringify(sidecar, null, 2) + '\n');
      done.push(pair.id);
    }
  } finally {
    await cdp.send('Browser.close').catch(() => {});
    cdp.close();
    proc.kill();
    await proc.exited;
    rmSync(profile, { recursive: true, force: true });
  }
  return done;
}
