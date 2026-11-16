# M1B evidence review (T12, AC-18.d)

Browser captures: `pnpm -C app/ui dev --port 5174` (5173 was held by another project's Vite), the omp browser at 1280x800 CSS viewport (PNG 1600x1000, devicePixelRatio 1.25), `?fixture=<screen>&theme=<t>` after `<html data-fixture-ready>`.

Shared defects (every screen built on the workspace fixture, both themes):
- S1 overlap: the request-options rows ("Verify TLS certificates / Proxy / Client certificate") are drawn on top of the bottom of the body editor; editor line 7 is clipped under "Verify TLS certificates".
- S2 clipped: the headers table is cut mid-row at the editor split (the "Host ... automatic" row shows only its top half).
- S3 truncation: the sidebar filter placeholder is cut off ("Filter by name, URL or m"); the header key "Authorization" is cut off ("Authorizatior").

## Browser (24)

| screen | light | dark |
|---|---|---|
| sidebar | DEFECT: S1-S3; no selected or hovered row, so selection state is not shown | DEFECT: S1-S3; no selected row |
| tabs | DEFECT: byte-identical to sidebar (same md5), so the fixture shows no tab-specific state (hover or dirty tab); S1-S3 | DEFECT: identical to sidebar-dark; S1-S3 |
| url-bar | DEFECT: identical to sidebar; URL is cut off at the field edge ("?notify=") with no focus state; S1-S3 | DEFECT: identical to sidebar-dark; S1-S3 |
| kv-table | DEFECT: identical to sidebar; S1-S3 (S2 is this component) | DEFECT: identical to sidebar-dark; S1-S3 |
| body-editor | DEFECT: identical to sidebar; S1 is this component (editor overlapped by the options rows) | DEFECT: identical to sidebar-dark; S1 |
| viewer | DEFECT: S1-S3 in the request pane; the response viewer itself is readable (status, tabs, syntax colours OK) | DEFECT: S1-S3; viewer readable, contrast OK |
| sent-timeline | DEFECT: S1-S3; sent panel, TLS and timing bars are readable and aligned | DEFECT: S1-S3; sent panel OK (201 badge, timing bars readable) |
| settings | DEFECT: the dialog runs to the bottom edge of the viewport (Theme select touches the edge, no bottom padding or visible scroll cue); close button is focused on open; S1-S3 behind the scrim | DEFECT: same layout as light (dialog reaches the viewport bottom); text contrast OK |
| toast | DEFECT: S1-S3 behind; toast stack is readable | DEFECT: S1-S3 behind; toast readable |
| dialog-confirm | DEFECT (minor): initial focus ring is on the close "x", not Cancel/Save; S1-S3 behind the scrim; dialog text and buttons OK | DEFECT (minor): same focus placement; contrast OK |
| dialog-conflict | DEFECT (minor): S1-S3 behind the scrim; dialog readable | DEFECT (minor): S1-S3 behind the scrim; dialog readable |
| workspace-start | DEFECT: "No workspace" header but the request tree is still listed below the recent list (inconsistent state); "Start from [Empty]" wraps so "Demo requests" drops to its own line; tree is cut off at the bottom ("Health check") with no scroll cue; S3 | DEFECT: same as light |

## Native (9) - none captured

| name | status |
|---|---|
| window-light, window-dark, window-inactive, menu-sidebar, menu-tabs, menu-kv, menu-viewer | BLOCKED |
| accent-changed | NEEDS-CONFIRM (manual: the user changes the accent colour in System Settings, then runs `scripts/shot-window.sh accent-changed`) |
| increase-contrast | NEEDS-CONFIRM (manual: the user turns on Increase Contrast in System Settings, then runs `scripts/shot-window.sh increase-contrast`) |

Why BLOCKED (two separate blockers, both seen on 2026-11-16):
1. Screen Recording permission is missing for the terminal/omp host: `screencapture -x -t png /tmp/x.png` fails with "could not create image from display" (rc=1), and `CGPreflightScreenCaptureAccess()` returns false. Fix: grant Screen Recording to the terminal (AC-18.e also needs this machine).
2. The app window never reaches the screen: `cargo build -p sendrook-app --features tauri/custom-protocol` after `pnpm -C app/ui build`, then running `target/debug/sendrook-app` (startup_ms=887). All 6 of its CGWindows (main 1280x800, id 18161) report `kCGWindowIsOnscreen` = false, and it has no System Events window. tauri.conf.json sets `visible: false` and relies on `revealWindow()` -> `getCurrentWindow().show()` in App.svelte (T9). This is a possible T9 defect, or show() is failing in this build mode; `tauri dev` was not tried because devUrl is hard-coded to port 5173, which another project holds. As a result `scripts/shot-window.sh window-light --pid <pid>` exits 2 ("no on-screen Sendrook window").
