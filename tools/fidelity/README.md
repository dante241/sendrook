# Mockup fidelity gate

Dev-only check that each fixture screen matches its design artboard (M4R D45–D47, AC-33).
Needs Python 3 with Pillow and numpy; not an app dependency.

- `screens.json`: pairs `{id, screen, theme, lang, artboard, crop?, masks}`. `crop` and `masks` are in
  artboard-window coordinates; every mask names its reason and phase (`native` chrome, a later phase,
  or `NEEDS-CONFIRM`).
- Capture (omp eval JS, headless WebKit), dev server on 5191:
  ```js
  // pnpm -C app/ui dev --port 5191 --strictPort
  const { capture } = await import('<repo>/tools/fidelity/capture.js');
  await capture({ browser, screens: ['main'] }); // omit screens for all pairs
  ```
- Score: `python3 tools/fidelity/compare.py [--screens main,palette]` writes
  `evidence/fidelity/diff/<id>.png` and `evidence/fidelity/REPORT.md`, exit 1 when a selected pair is
  under 98 % pixels within 16/255 or block SSIM 0.95, has no capture, or its capture is older than
  `app/ui/src` + `locales` (`src_hash`). `--report-only` never fails; `--self-test` checks the tool.
