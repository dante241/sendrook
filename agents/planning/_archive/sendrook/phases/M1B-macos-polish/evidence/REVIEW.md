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

## Converge round 1

T17 re-capture at 50296ca (after T14-T16): 24 browser PNG (1280x800, md5 pairwise distinct) + 11 native PNG; context in README.txt. Every PNG was looked at. Earlier issues: S1 (options drawn over the body) FIXED - the request pane shows one sub-tab panel at a time, nothing overlaps at 1280x800 or 800x500. S2 (headers table cut mid-row) FIXED - the table ends cleanly and the panel scrolls. S3 PARTLY FIXED - the filter placeholder is now "Filter" / "Lọc"; long header keys are still cut without an ellipsis ("Authorizatior", "Accept-Encou" in kv-table). N1 = S1 FIXED. N2 = S3 FIXED. N3 FIXED - the sidebar highlight follows the active tab (List users in every native shot, "Create user" in the fixtures).

New or remaining defects:
- R1 (DEFECT, AC-21.l): at 800x500 the sub-tab strip is cut off at the request pane edge: "Setti" (en) and "Cài đ" (vi). There is no overflow handling (no scroll, no "more" menu, no shrinking), so the Settings tab cannot be seen.
- R2 (DEFECT, minor): at 800x500 the method select (GET) takes about half of the URL row and the URL shows only "http://127.0"; the select is much wider than its text needs.
- R3 (minor): the count style differs between panes: request sub-tabs show "Headers (2)" (muted, in parentheses) but response tabs show "Headers 5" (no parentheses).
- R4 (DEFECT, minor): workspace-start - with the sidebar at 260 px the "Start from" row cuts every label: "Start fr...", "Em...", "Demo requ...". It stays on one row (AC-21.j), but the labels can't be read.

Sub-tabs compared with Postman: the layout matches Postman (Params · Headers (n) · Body · Settings under the URL bar, underline on the active tab, one panel filling the pane, auto headers collapsed behind "N automatic"). Differences: Postman shows the count as a coloured superscript and puts tabs that don't fit behind an overflow, while ours shows a muted "(n)" and simply clips (R1). Auth and Scripts tabs are missing by design (D17: they come in M3/M5).

### Browser (24)

| screen | light | dark |
|---|---|---|
| sidebar | OK: "Create user" selected in the tree and active in the tab bar; Headers sub-tab | OK |
| tabs | OK: pinned "Đăng nhập", dirty "Create user", preview tab, hover on tab 2 | OK |
| url-bar | OK: URL field focused; the long URL is cut at the field edge (normal for a single-line input) | OK |
| kv-table | OK, S3 remains: Headers (3) sub-tab, "4 automatic" expanded, nothing cut vertically; key cells cut without an ellipsis | same |
| body-editor | OK: Body sub-tab, JSON mode, editor fills the pane | OK |
| viewer | OK: 201 Created, Pretty JSON, syntax colours readable | OK |
| sent-timeline | OK: Sent tab, TLS and timing bars aligned and readable | OK |
| settings | OK: the dialog is shorter than the viewport and scrolls inside ("Editor font" under the scroll edge); first focus on the Proxy field, not the close x | OK |
| toast | OK: two toasts readable at the bottom right | OK |
| dialog-confirm | OK: initial focus ring on Cancel | OK |
| dialog-conflict | OK: conflict marker on the tab, dialog readable, focus on "Load disk version" | OK |
| workspace-start | R4: no tree (AC-21.j OK), recent list readable, "Start from" labels cut | R4, same |

### Native (11)

| name | verdict |
|---|---|
| window-dark | OK: Params (2) sub-tab, one panel, no overlap; traffic lights aligned; vibrancy sidebar; List users selected in both the tree and the tab bar |
| window-light | OK: same layout in Light, default blue accent (retaken on a fresh launch after the accent was restored) |
| window-inactive | OK: grey traffic lights, flat inactive sidebar, grey checkboxes |
| menu-sidebar | OK: native menu on the List users row |
| menu-tabs | OK: native menu on a tab (2 tabs open) |
| menu-kv | OK: native menu on query row 0 |
| menu-viewer | OK: native menu in the response body |
| accent-changed | OK: orange accent live on checkboxes, Bulk edit, tab underline and the selected tree row; the text selection in the viewer is orange too (AC-21.g; the round-0 blue-selection defect is fixed) |
| increase-contrast | OK: solid sidebar, stronger borders, Dark |
| window-min-light | DEFECT R1, R2: no overlap or vertical clipping; the sidebar, KV table and viewer fit; the sub-tab strip is cut at "Setti"; the URL shows "http://127.0" |
| window-min-vi | DEFECT R1, R2: Vietnamese labels fit everywhere ("Workspace gần đây", "Lọc", "Tham số truy vấn", "Sửa hàng loạt", "Đẹp/Gốc", "Không có môi trường"); the sub-tab strip is cut at "Cài đ" |

Not checked visually: the per-item states inside the native menus (the Wrap checkmark, disabled Close items) were too small to read at review scale; they are covered by the AC-21.e/f tests.

## Converge round 2

T19 re-capture at 692a8fd (after T18): 24 browser PNG (1280x800 shot directly at DPR 1, md5 pairwise distinct) + 11 native PNG; context in README.txt. Every PNG was looked at, plus close crops of the 800x500 request pane.

Round-1 verdicts:
- R1 (sub-tab strip cut at 800x500) FIXED, with one caveat (see R6): the strip now scrolls sideways and has a thin scrollbar. Dragging that scrollbar in the live app (800x500, vi) showed the whole "Cài đặt" tab, so Settings can be reached. A vertical mouse wheel over the strip does not scroll it (Shift+wheel and a trackpad swipe were not tried), and there is no overflow menu, so the scrollbar is the only visible cue.
- R2 (method field too wide) FIXED: GET takes about 115 px and the URL field about 250 px of the 420 px row ("http://127.0.0.1:8" visible, up from "http://127.0"). At 1280x800 the URL field takes most of the row.
- R3 (count style) FIXED: one CountBadge with a bare number everywhere: request "Params 2", "Headers 3"; response "Headers 7", "Cookies 1". Tabs with nothing to count (Daily stats) show no badge.
- R4 (Start from labels cut) FIXED: "Start from" is a one-column list; "Empty" and "Demo requests" are shown in full at 260 px.
- Long-key truncation (S3) FIXED: KV cells end with an ellipsis ("Authorizati…", "7f3c2a10-5d1e-4c2b…" in kv-table; "include_de…" in window-min-*). The full-text title tooltip was not captured (no hover shot).

800x500 (window-min-light en, window-min-vi vi): nothing overlaps vertically; the sidebar, KV table and empty-state text fit; Vietnamese labels fit ("Tham số truy vấn", "Sửa hàng loạt", "Thêm khoá", "Không có môi trường"). Counts match in both languages ("Params 2 / Headers 2", "Tham số 2 / Header 2").

New:
- R5 (minor, i18n): in Vietnamese the Headers sub-tab reads "Header" (singular) while everything else is translated; check that this is on purpose.
- R6 (DEFECT, NEEDS-CONFIRM): in both window-min PNG (Light, 1.5 s after the window was resized to 800x500) the sub-tab scrollbar is drawn across the lower half of the tab labels and the active-tab underline, so "Params"/"Tham số" look struck through. A later live shot of the same window in Dark, after scrolling, showed the labels cleanly above the scrollbar. This is either a layout bug at narrow width in Light or a transient state during the resize; recheck by resizing to 800x500 and waiting a few seconds.

### Browser (24)

| screen | light | dark |
|---|---|---|
| sidebar | OK | OK |
| tabs | OK: hover on tab 2; Daily stats preview has no badge | OK |
| url-bar | OK: method sized to POST, long URL cut at the field edge | OK |
| kv-table | OK: ellipsis on long key/value cells; "4 automatic" readable | OK |
| body-editor | OK | OK |
| viewer | OK: "Headers 7", "Cookies 1" badges | OK |
| sent-timeline | OK | OK |
| settings | OK | OK |
| toast | OK | OK |
| dialog-confirm | OK | OK |
| dialog-conflict | OK | OK |
| workspace-start | OK: one-column Start from, no tree | OK |

### Native (11)

| name | verdict |
|---|---|
| window-dark | OK: "Params 2 / Headers 2" badges, no strip overflow at 1280x800 |
| window-light | OK |
| window-inactive | OK: grey traffic lights, flat sidebar |
| menu-sidebar, menu-tabs, menu-kv, menu-viewer | OK: native menu on the List users row, a tab, KV row 0 (retaken after the first try hit the wrong spot) and the response body |
| accent-changed | OK: orange on checkboxes, tab underline, selected row and the viewer text selection |
| increase-contrast | OK: solid sidebar, stronger borders, Dark |
| window-min-light | OK except R6 |
| window-min-vi | OK except R5, R6 |

## Converge round 3

T20 recheck at 4ba1a58 ("sub-tab strip hides its scrollbar, vertical wheel scrolls it sideways"), after a fresh `pnpm -C app/ui build` + `cargo build`. Retaken: window-light, window-dark, window-min-light, window-min-vi, plus new window-min-vi-scrolled. The 800x500 shots were taken 3 s after the resize.

- R6 FIXED: no scrollbar is drawn in either 800x500 shot (en, vi) or in the scrolled one. The labels "Params 2 / Headers 2 / Body / Sett…" and "Tham số 2 / Header 2 / Body / Cài…" are whole vertically, and the active underline sits on the strip's bottom border line.
- R1 wheel caveat FIXED: 10 vertical wheel events (CGEvent, line units) over the strip scrolled it sideways in the live app: window-min-vi-scrolled shows "…am số 2 · Header 2 · Body · Cài đặt" with "Cài đặt" whole and the Tham số underline still on the bottom line. So Settings can be reached with the mouse wheel and no visible scrollbar.
- Remaining cue (minor, by design under D18?): with no scrollbar and no fade or chevron, the only hint that the strip overflows is the label cut at the right edge ("Sett", "Cài").
- window-light, window-dark (1280x800): strip fits, no scrollbar, underline on the bottom line; nothing else changed since round 2.
- window-min-vi-scrolled has grey traffic lights because Terminal.app (used by shot-window.sh) took focus just before the capture; not an app defect.
- R5 ("Header" singular in vi) unchanged.
