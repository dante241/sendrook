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

## Native (9) - captured 2026-11-16 15:02-15:10, each PNG looked at

Context: README.txt (native line). Shared native defects (every window shot):
- N1 = S1 natively: the request-options block overlaps the body area - "This request is sent without a body." is drawn under the "Timeout / No limit" row.
- N2 = S3 natively: sidebar filter placeholder cut off ("Filter by name, URL or m").
- N3: after opening List users from the tree, the sidebar highlight stays on "Create user" (previously clicked row) while the active tab and editor show List users, so the selected row does not follow the active tab (seen in window-light/dark/inactive/accent-changed/menu-*; the fresh launch in increase-contrast highlights List users correctly).

| name | status | what it shows / defects |
|---|---|---|
| window-dark | OK + N1-N3 | Dark, focused: coloured traffic lights in line with the tab row, translucent sidebar (vibrancy, desktop tint shows through), opaque panes, blue accent on checkboxes/links/tab underline, readable text and JSON syntax colours. |
| window-light | OK + N1-N3 | Light: light vibrancy sidebar, white panes, blue accent; text contrast fine. Muted header-table text ("automatic", "replaced by yours") is light grey but still legible. |
| window-inactive | OK + N1-N3 | Finder frontmost: traffic lights grey, sidebar falls back to the flat inactive material, checkboxes turn grey (accent dropped) as native apps do; links ("Bulk edit", "Override") stay blue - minor deviation from AppKit, which greys link-like controls less consistently, acceptable. |
| menu-sidebar | OK | Native dark NSMenu on the "List users" row: Copy as cURL, Copy file path, Reveal in Finder / New request, Rename, Duplicate / Delete; separators match AC-12.a. |
| menu-tabs | OK | Native NSMenu on the tab: Pin tab / Close other tabs, Close tabs to the right, Close all tabs; with one tab, "Close other tabs" and "Close tabs to the right" are still enabled - minor (they do nothing). |
| menu-kv | OK | Native NSMenu on query row 0 (drag-handle cell): Copy key, Copy value / Turn off, Move up (disabled on row 0), Move down / Delete row. Opening it on a text cell gives the webview's own text menu by design. |
| menu-viewer | OK | Native NSMenu in the response body: Copy body, Save body to a file, Find in body, Wrap lines. "Wrap lines" has no checkmark for its current state - minor. |
| accent-changed | OK + N1-N3 | System accent switched to orange live (no relaunch): checkboxes, "Bulk edit", "Override", tab underline all orange. Defect (minor): the text selection in the viewer ("ada@example.com") stays blue instead of the orange highlight colour. |
| increase-contrast | OK + N1-N2 | Increase Contrast on (Dark, relaunched): sidebar is a solid fill (no vibrancy), table/field borders clearly stronger (border pixel 50,54,59 -> 112,117,124), tab and pane separators visible. Only the Dark variant was captured. |

Earlier blockers resolved on this attempt: the window now shows (1efdcd2); Screen Recording is used via Terminal.app (the omp/Ghostty shell still fails `screencapture`, although Ghostty is allowed in TCC); the screen lock that blanked the first captures was lifted by the user.

`scripts/shot-window.sh` fixes made during this attempt: the permission check ignored that Window Server's "Menubar" window always keeps its name, so it reported permission as granted and the script then died with exit 1 instead of 2 (AC-18.e); and screencapture refused the hidden, extension-less temp path (`.<name>.XXXXXX`) - the temp file is now `<mktemp -d>/<name>.png`.
