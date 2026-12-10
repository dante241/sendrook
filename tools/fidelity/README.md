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

## Re-rendered references (`refs/`)

The Design System artboards `DSControls`, `DSComponents`, `DSFoundations` (and `…Dark`) were exported
where SF was missing, so their text fell back to Inter / JetBrains Mono, although their source declares
the same font stack as the app. The `ds-*` pairs therefore compare against `refs/<Artboard>.png`,
re-rendered from `docs/design/sendrook-ui/source/<Artboard>.dc.html` with headless Chrome at device scale
factor 1 on macOS (SF present), at the artboard size, `?dark=1` for dark. The originals stay untouched.
Their `crop` drops the white export strip below the page (white in dark too).

| artboard | original vs re-render | original vs source forced to Inter |
|---|---|---|
| DSControls / Dark | 97.22 % · 0.937 / 97.26 % · 0.938 | 98.64 % · 0.984 |
| DSComponents / Dark | 97.66 % · 0.956 / 97.72 % · 0.958 | 98.76 % · 0.985 |
| DSFoundations / Dark | 97.64 % · 0.952 / 97.68 % · 0.952 | 98.52 % · 0.974 |
