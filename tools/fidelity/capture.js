// Captures the fixture screens for the mockup fidelity gate (tools/fidelity/compare.py).
//
// Usage, from omp eval (JS, headless WebKit `browser`), with the dev server running:
//   pnpm -C app/ui dev --port 5191 --strictPort
//   const { capture } = await import('<repo>/tools/fidelity/capture.js');
//   await capture({ browser, screens: ['main', 'palette'] }); // omit `screens` for every pair
//   python3 tools/fidelity/compare.py --screens main,palette
//
// For each pair of tools/fidelity/screens.json (filtered by fixture screen) it opens
// `/?fixture=<screen>&theme=<theme>&lang=<lang>` at a viewport the size of the artboard window
// (`compare.py --frame <id>`), waits for `html[data-fixture-ready]`, fonts and two frames, then writes
// evidence/fidelity/app/<id>.png and <id>.json (`src_hash` from `compare.py --hash`).
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, '..', '..');
const OUT = join(ROOT, 'agents/planning/sendrook/phases/M4R-ui-redesign/evidence/fidelity/app');

function compare(...args) {
  const run = Bun.spawnSync(['python3', join(HERE, 'compare.py'), ...args], { cwd: ROOT });
  if (run.exitCode !== 0) throw new Error(`compare.py ${args.join(' ')}: ${run.stderr.toString()}`);
  return run.stdout.toString().trim();
}

/** Captures every selected pair; returns their ids. */
export async function capture({ browser, screens, port = 5191, name = 'fidelity' }) {
  const pairs = JSON.parse(readFileSync(join(HERE, 'screens.json'), 'utf8')).filter(
    (p) => !screens?.length || screens.includes(p.screen),
  );
  const srcHash = compare('--hash');
  mkdirSync(OUT, { recursive: true });
  const tab = await browser.open({ name });
  const done = [];
  for (const pair of pairs) {
    const [width, height] = compare('--frame', pair.id).split('x').map(Number);
    const url = `http://localhost:${port}/?fixture=${pair.screen}&theme=${pair.theme}&lang=${pair.lang}`;
    await tab.emulate({ viewport: { width, height } });
    await tab.goto(url);
    await tab.waitFor('html[data-fixture-ready]');
    await tab.evaluate(async () => {
      await document.fonts.ready;
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    });
    await tab.screenshot({ path: join(OUT, `${pair.id}.png`) });
    const sidecar = { id: pair.id, url, viewport: { width, height }, src_hash: srcHash };
    writeFileSync(join(OUT, `${pair.id}.json`), JSON.stringify(sidecar, null, 2) + '\n');
    done.push(pair.id);
  }
  return done;
}
