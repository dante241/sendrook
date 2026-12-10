# Mockup fidelity gate

Dev-only check that each fixture screen matches its design artboard.
Needs Python 3 with Pillow and numpy; not an app dependency.

- `screens.json`: pairs `{id, screen, theme, lang, artboard, crop?, masks}`. `crop` and `masks` are in
  artboard-window coordinates; every mask names its reason and phase (`native` chrome, a later phase,
  or `NEEDS-CONFIRM`).
- Capture (omp eval JS under Bun, headless Chrome at device scale factor 1), dev server on 5191:
  ```js
  // pnpm -C app/ui dev --port 5191 --strictPort
  const { capture } = await import('<repo>/tools/fidelity/capture.js');
  await capture({ screens: ['main'] }); // omit screens for all pairs; `port` for another dev server,
  // `evidence` for another evidence dir (then `compare.py --evidence <dir>`)
  ```
  It starts its own Chrome (`CHROME_PATH`, default the macOS install) over the DevTools protocol and,
  per pair, waits for `html[data-fixture-ready]`, fonts, every finite animation (a window fading in)
  and two frames before the screenshot.
- Why Chrome: the artboard PNGs are Chrome renders, and text rasterisation differs between engines.
  `Main.dc.html` itself (same markup and `mac.css`), scored as `main-light`: headless WebKit
  96.73 % / SSIM 0.902 (even with the best ±2 px shift per block only 97.60 % / 0.958, the rest is
  glyph antialiasing), headless Chrome 98.16 % / 0.960. A WebKit capture cannot reach the gate.
- Score: `python3 tools/fidelity/compare.py [--screens main,palette]` writes
  `evidence/fidelity/diff/<id>.png` and `evidence/fidelity/REPORT.md`, exit 1 when a selected pair is
  under 98 % pixels within 16/255 or block SSIM 0.95, has no capture, or its capture is older than
  `app/ui/src` + `locales` (`src_hash`). `--report-only` never fails; `--self-test` checks the tool;
  `--evidence <dir>` scores the captures of another evidence directory and writes its diffs and report there.

## Re-rendered references (`refs/`)

Every pair compares against `refs/<Artboard>.png`, not the exported PNG in `docs/design/sendrook-ui/screens/`
(kept untouched). Some exports were made where SF was missing, so their text fell back to Inter / JetBrains
Mono although every source declares the app's font stack (measured on DSControls: original vs the source
forced to Inter 98.64 % · 0.984, vs SF 97.43 % · 0.941). `render-refs.sh` re-renders each artboard from
`docs/design/sendrook-ui/source/<Artboard>.dc.html` with `dc-runtime.js` (data-props defaults, `dc-import`
props such as `dark`, `req-tab`, `toast`), headless Chrome at device scale factor 1 on macOS, at the
`canvas.json` board size; WorkspaceSettings keeps the page scrollbar its export shows. Every ref yields the
same window frame as its original, so frames, crops and masks are unchanged. The `ds-*` `crop` drops the
white export strip below the page (white in dark too).

Sanity, original export vs ref over the whole artboard (text rendering differs, layout does not):

| artboard | pixel · SSIM |
|---|---|
| Main | 98.02 % · 0.957 |
| MainVi | 98.00 % · 0.957 |
| MainDark | 97.45 % · 0.946 |
| AuthTypes | 97.08 % · 0.936 |
| EditorDetails | 97.62 % · 0.950 |
| SidebarOps | 97.95 % · 0.952 |
| SidebarFilter | 98.33 % · 0.961 |
| WorkspaceSwitch | 97.80 % · 0.952 |
| Welcome | 99.12 % · 0.985 |
| WelcomeDark | 99.13 % · 0.984 |
| NewWorkspace | 97.55 % · 0.948 |
| WorkspaceSettings | 96.77 % · 0.935 |
| Onboarding | 98.00 % · 0.956 |
| ErrorToast | 97.44 % · 0.946 |
| EmptyState | 98.28 % · 0.964 |
| ShortcutSheet | 97.88 % · 0.953 |
| CommandPalette | 98.14 % · 0.960 |
| CommandPaletteDark | 98.26 % · 0.959 |
| Environments | 98.06 % · 0.961 |
| EnvironmentsDark | 98.03 % · 0.961 |
| Settings | 99.04 % · 0.977 |
| SettingsDark | 99.04 % · 0.977 |
| Cookies | 98.13 % · 0.959 |
| CookiesDark | 98.22 % · 0.960 |
| FileConflict | 97.80 % · 0.953 |
| Import | 97.22 % · 0.940 |
| ImportDark | 97.32 % · 0.941 |
| CodeSnippet | 97.55 % · 0.948 |
| Docs | 98.44 % · 0.966 |
| PromptVars | 97.89 % · 0.951 |
| ScriptsTests | 97.70 % · 0.957 |
| DSControls | 97.43 % · 0.941 |
| DSControlsDark | 97.47 % · 0.943 |
| DSComponents | 97.99 % · 0.962 |
| DSComponentsDark | 98.03 % · 0.963 |
| DSFoundations | 97.68 % · 0.953 |
| DSFoundationsDark | 97.73 % · 0.953 |
