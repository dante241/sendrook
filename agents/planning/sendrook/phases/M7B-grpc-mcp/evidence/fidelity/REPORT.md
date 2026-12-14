# Mockup fidelity

Written by `python3 tools/fidelity/compare.py`; captures by `tools/fidelity/capture.js`.
Gate per pair: ≥ 98 % of unmasked window pixels within 16/255 on every channel and mean grey SSIM over 16 px blocks ≥ 0.95. Masks list reason and phase; heatmaps in `diff/` hatch masked areas. A pair with regions (D64) is gated on the union of its aligned regions (app box against ref box); its row shows the union. A region under the same thresholds is a WARN, listed with its cause below the table, not a failure.
Source hash `1d263bf7061fcafc` (app/ui/src + locales).

**26 / 54 pairs pass.**

| id | artboard | pixel % | SSIM | result | images | masked areas |
|---|---|---|---|---|---|---|
| main-light | Main | 98.93 | 0.973 | PASS · 3 WARN | [app](app/main-light.png) · [diff](diff/main-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| main-vi | MainVi | 98.80 | 0.967 | PASS · 3 WARN | [app](app/main-vi.png) · [diff](diff/main-vi.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| main-dark-dark | MainDark | 98.70 | 0.965 | PASS · 3 WARN | [app](app/main-dark-dark.png) · [diff](diff/main-dark-dark.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| auth-types-light | AuthTypes | 98.81 | 0.974 | PASS · 1 WARN | [app](app/auth-types-light.png) · [diff](diff/auth-types-light.png) | native window chrome ×11; M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); "Amazon Cognito · Plugin" auth type (M11); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| editor-details-light | EditorDetails | 98.28 | 0.959 | PASS · 4 WARN | [app](app/editor-details-light.png) · [diff](diff/editor-details-light.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74); URL field focus ring: the mockup draws two focused fields; the app focuses one (the header name field with its suggestions) (mockup) |
| sidebar-ops-light | SidebarOps | 99.04 | 0.972 | PASS · 2 WARN | [app](app/sidebar-ops-light.png) · [diff](diff/sidebar-ops-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| sidebar-filter-light | SidebarFilter | — | — | FAIL (missing capture) | — | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65) |
| workspace-switch-light | WorkspaceSwitch | 98.09 | 0.968 | PASS · 3 WARN | [app](app/workspace-switch-light.png) · [diff](diff/workspace-switch-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): the workspace switcher moved to the status-bar chip, so its popover no longer opens from the sidebar title (mockup box of the old popover) (D39); M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the workspace switcher moved to the status-bar chip, so its popover opens above the status bar over the request pane (app box of the new chip and popover) (D39); M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); Clone Git Repository… menu item (M10); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74); D75 workspace popover: a search field over the recent workspaces, the gone folder listed disabled, Manage Workspaces…, no Clone; its rows and actions sit lower and the popover ends higher than the mockup's menu (app and mockup box) (D75) |
| welcome-light | Welcome | — | — | FAIL (missing capture) | — | native window chrome ×9; Clone Git Repository… (M10); D61 app logo changed after the artboard (D61); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| welcome-dark | WelcomeDark | — | — | FAIL (missing capture) | — | native window chrome ×9; Clone Git Repository… (M10); D61 app logo changed after the artboard (D61); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| new-workspace-light | NewWorkspace | 99.06 | 0.974 | PASS · 3 WARN | [app](app/new-workspace-light.png) · [diff](diff/new-workspace-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); new-workspace-sheet over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D66 workspace avatar colour from its name (app and mockup box) (D66); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| workspace-settings-light | WorkspaceSettings | — | — | FAIL (missing capture) | — | native window chrome ×6; Repository row (Open Git…) (M10); Data on this Mac: the Cookies and Secrets rows (counts not part of history; Secrets falls below the window) (NEEDS-CONFIRM); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| onboarding-light | Onboarding | 98.35 | 0.955 | PASS · 4 WARN | [app](app/onboarding-light.png) · [diff](diff/onboarding-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D61 app logo changed after the artboard (D61); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); onboarding over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| error-toast-light | ErrorToast | 99.02 | 0.961 | PASS · 3 WARN | [app](app/error-toast-light.png) · [diff](diff/error-toast-light.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); cards svelte-1a4yyj2 over the panes: scored in its own region; the panes under it sit 38 px higher (D62) (D62); cards svelte-1a4yyj2 over the panes: scored in its own region; the panes under it sit 19 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| empty-state-light | EmptyState | 98.83 | 0.955 | PASS · 4 WARN | [app](app/empty-state-light.png) · [diff](diff/empty-state-light.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| shortcut-sheet-light | ShortcutSheet | 98.93 | 0.961 | PASS · 3 WARN | [app](app/shortcut-sheet-light.png) · [diff](diff/shortcut-sheet-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); run-collection command (Run Collection..., Shift Cmd R) joins the Requests group of the shortcut sheet, a row the mockup predates (D59), pushing the rows after it down (app and mockup box) (D59); toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); cheatsheet over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D67 the inspector toggle left the toolbar for a shortcut (Option-Command-B), so the View group of the cheat sheet gains its row and the rows below move down (app and mockup box) (D67); D37 Show history or requests (Command-Y) joins the View group of the cheat sheet, so Settings moves down a row and the sheet is 30 px taller (app and mockup box) (D37); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| palette-light | CommandPalette | 99.29 | 0.978 | PASS · 3 WARN | [app](app/palette-light.png) · [diff](diff/palette-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); palette over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| palette-dark | CommandPaletteDark | 99.37 | 0.978 | PASS · 2 WARN | [app](app/palette-dark.png) · [diff](diff/palette-dark.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); palette over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| environments-light | Environments | — | — | FAIL (missing capture) | — | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): the environment + moved from the sidebar foot to the Environments section header, so the +/- foot bar is gone and the section headers below sit lower (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): key-value tables get clearer headers and add rows: the header row is set bolder and New variable gains its + (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status bar shows in every view, so the Environments view gains it where the mockup has none (app and mockup box) (D39); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70) |
| environments-dark | EnvironmentsDark | — | — | FAIL (missing capture) | — | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): the environment + moved from the sidebar foot to the Environments section header, so the +/- foot bar is gone and the section headers below sit lower (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): key-value tables get clearer headers and add rows: the header row is set bolder and New variable gains its + (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status bar shows in every view, so the Environments view gains it where the mockup has none (app and mockup box) (D39); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70) |
| settings-light | Settings | — | — | FAIL (missing capture) | — | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| settings-dark | SettingsDark | — | — | FAIL (missing capture) | — | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| cookies-light | Cookies | 98.66 | 0.956 | PASS · 4 WARN | [app](app/cookies-light.png) · [diff](diff/cookies-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); cookies-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| cookies-dark | CookiesDark | 98.87 | 0.956 | PASS · 3 WARN | [app](app/cookies-dark.png) · [diff](diff/cookies-dark.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); cookies-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| file-conflict-light | FileConflict | 98.08 | 0.960 | PASS · 3 WARN | [app](app/file-conflict-light.png) · [diff](diff/file-conflict-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); conflict-alert over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| import-light | Import | 99.04 | 0.974 | PASS · 2 WARN | [app](app/import-light.png) · [diff](diff/import-light.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); import-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| import-dark | ImportDark | 99.09 | 0.970 | PASS · 2 WARN | [app](app/import-dark.png) · [diff](diff/import-dark.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); import-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| drag-drop-light | DragDrop | 98.69 | 0.959 | PASS · 6 WARN | [app](app/drag-drop-light.png) · [diff](diff/drag-drop-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74); drop-import overlay over the panes: scored in its own regions; the panes under it sit 38 px higher (D62) (D62); D6/D27: no parse while hovering; the overlay caption shows only the file name where the artboard adds "· Postman v2.1 · 36 requests" (app and mockup box) (M4C-D27) |
| code-snippet-light | CodeSnippet | 98.82 | 0.958 | PASS · 4 WARN | [app](app/code-snippet-light.png) · [diff](diff/code-snippet-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); snippet-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| docs-light | Docs | — | — | FAIL (missing capture) | — | native window chrome ×9 |
| prompt-vars-light | PromptVars | 98.79 | 0.966 | PASS · 4 WARN | [app](app/prompt-vars-light.png) · [diff](diff/prompt-vars-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); prompt-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| console-light | ScriptsTests | — | — | FAIL (missing capture) | — | native window chrome ×9; D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the active request tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| ds-controls-light | DSControls | — | — | FAIL (missing capture) | — | — |
| ds-controls-dark | DSControlsDark | — | — | FAIL (missing capture) | — | — |
| ds-components-light | DSComponents | — | — | FAIL (missing capture) | — | D61 app logo changed after the artboard (D61) |
| ds-components-dark | DSComponentsDark | — | — | FAIL (missing capture) | — | D61 app logo changed after the artboard (D61) |
| ds-foundations-light | DSFoundations | — | — | FAIL (missing capture) | — | D61 app logo changed after the artboard (D61) |
| ds-foundations-dark | DSFoundationsDark | — | — | FAIL (missing capture) | — | D61 app logo changed after the artboard (D61) |
| history-light | History | — | — | FAIL (missing capture) | — | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65) |
| history-dark | HistoryDark | — | — | FAIL (missing capture) | — | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65) |
| settings-data-light | SettingsData | — | — | FAIL (missing capture) | — | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| settings-data-dark | SettingsDataDark | — | — | FAIL (missing capture) | — | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| scripts-tests-light | ScriptsTests | 98.44 | 0.953 | PASS · 3 WARN | [app](app/scripts-tests-light.png) · [diff](diff/scripts-tests-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65) |
| workspace-trust-light | WorkspaceTrust | 98.04 | 0.969 | PASS · 2 WARN | [app](app/workspace-trust-light.png) · [diff](diff/workspace-trust-light.png) | native window chrome ×9; D64: assertion table follows the ScriptsTests artboard; the WorkspaceTrust artboard draws an older three-column table behind the backdrop (D64); M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); trust alert over the dimmed panes: scored in its own region; the panes under it sit 38 px higher (D62) (D62); D61 app logo changed after the artboard: the Alert draws the 72 px app icon with its warning badge where the artboard has a 64 px brand tile (app and mockup box) (D61) |
| runner-light | Runner | — | — | FAIL (missing capture) | — | native window chrome ×9; D14, D36: the CI hint carries `--delay-request 200` so the command reproduces the run, where the artboard's line goes on with ` \` after `--iterations 3` (D14); D14, D36: the CI hint's `--data customers.csv --reporter` line follows `--delay-request 200` and has no continuation indent, where the artboard's is indented after ` \` (D14) |
| runner-dark | RunnerDark | — | — | FAIL (missing capture) | — | native window chrome ×9; D14, D36: the CI hint carries `--delay-request 200` so the command reproduces the run, where the artboard's line goes on with ` \` after `--iterations 3` (D14); D14, D36: the CI hint's `--data customers.csv --reporter` line follows `--delay-request 200` and has no continuation indent, where the artboard's is indented after ` \` (D14) |
| loadtest-light | LoadTest | — | — | FAIL (missing capture) | — | native window chrome ×9; D17: one `Export ▾` menu button (HTML report / JSON results) replaces the artboard's `Export HTML Report` button (D17); D54: the Save… `+` icon button at the head of `Load tests`; the artboard has no Save button (D54) |
| loadtest-dark | LoadTestDark | — | — | FAIL (missing capture) | — | native window chrome ×9; D17: one `Export ▾` menu button (HTML report / JSON results) replaces the artboard's `Export HTML Report` button (D17); D54: the Save… `+` icon button at the head of `Load tests`; the artboard has no Save button (D54) |
| graphql-light | GraphQL | — | — | FAIL (missing capture) | — | native window chrome ×9; header strip: the mockup's 44 px toolbar holds the request title and its caption, Refetch Schema or the protocol switch; the app has no toolbar title over a request and draws its 40 px tab row there (M7A-D21, D64) (M7A-D21); Protocols rows from MQTT down: MQTT, Socket.IO and SOAP requests come in M8, so the gRPC and MCP rows sit higher in the app (D44) (M8); Git bar at the foot of the sidebar (M10); GraphQL section tabs after Auth (Scripts, Settings, Docs): the app has them, the mockup stops at Auth (M7A-D18) (M7A-D18); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); response tab strip: the app keeps the ResponseViewer tabs and status, the mockup draws its own Body / Headers / Timeline strip (M7A-D18) (M7A-D18); response body: the app keeps ResponseViewer (its view toolbar and the whole 48-country answer, pretty-printed); the mockup draws its own 7-line compact body ending "… 46 more" (M7A-D18; the viewer is scored in main-light and editor-details) (M7A-D18); subscription hint in the editor foot: subscriptions come in M8 (D21); app and mockup position (M8); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); completion popup and its shadow, mockup box, masked in the editor under it; scored as overlay completion (D62, D64) (D62); completion popup and its shadow, app box (in mockup coordinates), masked in the editor under it; scored as overlay completion (D62, D64) (D62); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73) |
| graphql-dark | GraphQLDark | — | — | FAIL (missing capture) | — | native window chrome ×9; header strip: the mockup's 44 px toolbar holds the request title and its caption, Refetch Schema or the protocol switch; the app has no toolbar title over a request and draws its 40 px tab row there (M7A-D21, D64) (M7A-D21); Protocols rows from MQTT down: MQTT, Socket.IO and SOAP requests come in M8, so the gRPC and MCP rows sit higher in the app (D44) (M8); Git bar at the foot of the sidebar (M10); GraphQL section tabs after Auth (Scripts, Settings, Docs): the app has them, the mockup stops at Auth (M7A-D18) (M7A-D18); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); response tab strip: the app keeps the ResponseViewer tabs and status, the mockup draws its own Body / Headers / Timeline strip (M7A-D18) (M7A-D18); response body: the app keeps ResponseViewer (its view toolbar and the whole 48-country answer, pretty-printed); the mockup draws its own 7-line compact body ending "… 46 more" (M7A-D18; the viewer is scored in main-light and editor-details) (M7A-D18); subscription hint in the editor foot: subscriptions come in M8 (D21); app and mockup position (M8); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); completion popup and its shadow, mockup box, masked in the editor under it; scored as overlay completion (D62, D64) (D62); completion popup and its shadow, app box (in mockup coordinates), masked in the editor under it; scored as overlay completion (D62, D64) (D62); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73) |
| realtime-light | Realtime | — | — | FAIL (missing capture) | — | native window chrome ×9; header strip: the mockup's 44 px toolbar holds the request title and its caption, Refetch Schema or the protocol switch; the app has no toolbar title over a request and draws its 40 px tab row there (M7A-D21, D64) (M7A-D21); Protocols rows from MQTT down: MQTT, Socket.IO and SOAP requests come in M8, so the gRPC and MCP rows sit higher in the app (D44) (M8); Git bar at the foot of the sidebar (M10); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73) |
| realtime-dark | RealtimeDark | — | — | FAIL (missing capture) | — | native window chrome ×9; header strip: the mockup's 44 px toolbar holds the request title and its caption, Refetch Schema or the protocol switch; the app has no toolbar title over a request and draws its 40 px tab row there (M7A-D21, D64) (M7A-D21); Protocols rows from MQTT down: MQTT, Socket.IO and SOAP requests come in M8, so the gRPC and MCP rows sit higher in the app (D44) (M8); Git bar at the foot of the sidebar (M10); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73) |
| grpc-light | Grpc | 98.71 | 0.965 | PASS · 8 WARN | [app](app/grpc-light.png) · [diff](diff/grpc-light.png) | native window chrome ×9; Protocols rows from MQTT down: MQTT, Socket.IO and SOAP requests come in M8, so the gRPC and MCP rows sit higher in the app (D44) (M8); Git bar at the foot of the sidebar (M10); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); header strip: the mockup 44 px toolbar holds the request title, its caption and the header controls; the app draws its 40 px tab row there and the header controls sit in the editor bar (M7B-D42, D62) (M7B-D42); D65 one selected style (accent tint, accent text, semibold) on the selected tab, segment or row (app and mockup box) (D65) |
| mcp-light | McpClient | 98.74 | 0.964 | PASS · 6 WARN | [app](app/mcp-light.png) · [diff](diff/mcp-light.png) | native window chrome ×9; Protocols rows from MQTT down: MQTT, Socket.IO and SOAP requests come in M8, so the gRPC and MCP rows sit higher in the app (D44) (M8); Git bar at the foot of the sidebar (M10); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); header strip: the mockup 44 px toolbar holds the request title, its caption and the header controls; the app draws its 40 px tab row there and the header controls sit in the editor bar (M7B-D42, D62) (M7B-D42); D65 one selected style (accent tint, accent text, semibold) on the selected tab, segment or row (app and mockup box) (D65) |

## WARN regions

Regions under the per-pair thresholds; their pair passes or fails on the union.

| pair | region | pixel % | SSIM | cause |
|---|---|---|---|---|
| main-light | url bar | 97.58 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| main-light | request footer | 93.76 | 0.766 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| main-light | status bar | 98.98 | 0.938 | — |
| main-vi | url bar | 97.58 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| main-vi | request footer | 93.12 | 0.723 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| main-vi | status bar | 98.87 | 0.944 | — |
| main-dark-dark | url bar | 97.68 | 0.974 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| main-dark-dark | request pane | 98.23 | 0.948 | — |
| main-dark-dark | status bar | 97.87 | 0.942 | — |
| auth-types-light | url bar | 97.99 | 0.987 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| editor-details-light | url bar | 97.02 | 0.953 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| editor-details-light | request pane | 98.43 | 0.948 | — |
| editor-details-light | response pane | 97.81 | 0.961 | — |
| editor-details-light | status bar | 97.64 | 0.931 | — |
| sidebar-ops-light | url bar | 97.58 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| sidebar-ops-light | status bar | 98.32 | 0.933 | — |
| workspace-switch-light | sidebar | 96.09 | 0.881 | workspace popover (D75): search field in place of the caption, the gone folder listed, no Clone Git Repository… item (M10), so its rows do not line up with the mockup's menu; no ⇧⌘N/⌘O hints; fixture workspace names and avatar colours |
| workspace-switch-light | url bar | 82.47 | 0.771 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| workspace-switch-light | request footer | 91.69 | 0.668 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| new-workspace-light | url bar | 92.86 | 0.908 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| new-workspace-light | request footer | 94.03 | 0.773 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| new-workspace-light | status bar | 99.00 | 0.941 | — |
| onboarding-light | url bar | 88.58 | 0.850 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| onboarding-light | request footer | 93.88 | 0.742 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| onboarding-light | response pane | 98.60 | 0.948 | the response empty state is centred in a pane 38 px taller (D62), so it sits 19 px lower than the mockup's |
| onboarding-light | overlay onboarding | 97.42 | 0.934 | welcome copy differs from the mockup's and Skip is a button, not a link |
| error-toast-light | url bar | 97.58 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| error-toast-light | request pane | 98.70 | 0.938 | Settings rows: Proxy and Client certificate show the app's `Not set` / `Built-in default` (sources from settings_explain) where the mockup writes `System (PAC)` / `None for httpbin.org`, `Matched by host` |
| error-toast-light | status bar | 98.98 | 0.938 | — |
| empty-state-light | url bar | 97.58 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| empty-state-light | request pane | 99.21 | 0.949 | — |
| empty-state-light | request footer | 93.64 | 0.736 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| empty-state-light | status bar | 98.98 | 0.938 | — |
| shortcut-sheet-light | url bar | 94.66 | 0.930 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| shortcut-sheet-light | request footer | 94.01 | 0.772 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| shortcut-sheet-light | overlay cheatsheet | 97.88 | 0.920 | shortcut list comes from the app's command registry (Show as code, Undo, ⌘B, Keyboard shortcuts) where the mockup lists other commands; filter field focused |
| palette-light | url bar | 93.01 | 0.915 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| palette-light | request footer | 94.01 | 0.772 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| palette-light | status bar | 99.00 | 0.941 | — |
| palette-dark | url bar | 93.72 | 0.893 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| palette-dark | request footer | 94.50 | 0.784 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| cookies-light | url bar | 95.02 | 0.927 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| cookies-light | request footer | 93.88 | 0.742 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| cookies-light | status bar | 99.00 | 0.941 | — |
| cookies-light | overlay cookies-dialog | 97.26 | 0.913 | cookie rows sorted by domain with another row selected (fixture jar), so the detail fields differ; +/− symbol icons; Done 84 px vs 70 px |
| cookies-dark | url bar | 95.86 | 0.915 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| cookies-dark | request footer | 94.37 | 0.758 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| cookies-dark | overlay cookies-dialog | 97.64 | 0.909 | cookie rows sorted by domain with another row selected (fixture jar), so the detail fields differ; +/− symbol icons; Done 84 px vs 70 px |
| file-conflict-light | url bar | 83.66 | 0.789 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| file-conflict-light | request footer | 93.88 | 0.742 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| file-conflict-light | overlay conflict-alert | 95.91 | 0.892 | alert title weight and message copy differ from the mockup's |
| import-light | request footer | 94.01 | 0.772 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| import-light | status bar | 99.00 | 0.941 | — |
| import-dark | request footer | 94.50 | 0.784 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| import-dark | overlay import-dialog | 98.35 | 0.949 | — |
| drag-drop-light | sidebar | 98.41 | 0.894 | the mockup draws the native drag image (the "PUT Update user" chip) beside List users; a scripted HTML5 dragstart starts no OS drag, so the app hides its ghost once the browser would have taken it |
| drag-drop-light | url bar | 97.61 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| drag-drop-light | request footer | 93.90 | 0.769 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| drag-drop-light | response pane | 98.02 | 0.933 | Headers tab: the mockup sets header names and values in mono and shows content-length 1214; the kit Table uses the body font and the fixture echo is 356 B |
| drag-drop-light | overlay drop-import | 96.75 | 0.941 | the overlay uses the kit's arrow-down-to-line icon and the --fs-title token where the mockup inlines its own 40 px SVG (stroke 1.4) and a 15 px title |
| drag-drop-light | overlay drop-import right edge | 93.56 | 0.839 | — |
| code-snippet-light | url bar | 96.91 | 0.946 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| code-snippet-light | request footer | 93.88 | 0.742 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| code-snippet-light | status bar | 99.00 | 0.941 | — |
| code-snippet-light | overlay snippet-dialog | 98.24 | 0.939 | language order (Rust before Python), focus ring on the selected language, note copy and Done/Copy widths |
| prompt-vars-light | url bar | 87.78 | 0.856 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| prompt-vars-light | request footer | 93.88 | 0.742 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| prompt-vars-light | status bar | 99.00 | 0.941 | — |
| prompt-vars-light | overlay prompt-dialog | 98.20 | 0.944 | traceId field empty without the mockup's placeholder text |
| scripts-tests-light | url bar | 97.58 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| scripts-tests-light | request pane | 97.19 | 0.900 | — |
| scripts-tests-light | status bar | 98.98 | 0.938 | — |
| workspace-trust-light | url bar | 82.59 | 0.778 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is in the Alert (the mockup draws every field focused at once), so the app has no focus ring |
| workspace-trust-light | overlay trust-alert | 96.48 | 0.922 | same text, wrap and buttons; sub-pixel line offsets: the two title lines, the body's last line (requests.) and the hint's first line sit about 1 px off the artboard's, and the Alert's rounded lower corners and shadow edge differ (the app's Alert ends 10 px higher, D61 icon) |
| grpc-light | request line URL | 90.49 | 0.840 | — |
| grpc-light | request line method and Invoke | 89.86 | 0.851 | — |
| grpc-light | message foot | 95.08 | 0.833 | — |
| grpc-light | results tabs | 96.04 | 0.882 | — |
| grpc-light | results row 1 | 89.80 | 0.811 | — |
| grpc-light | results row 2 | 93.50 | 0.970 | — |
| grpc-light | results row 3 | 93.65 | 0.970 | — |
| grpc-light | results row 4 | 95.87 | 0.922 | — |
| mcp-light | request line transport and command | 88.96 | 0.785 | — |
| mcp-light | request line Restart | 95.38 | 0.988 | — |
| mcp-light | call form | 95.03 | 0.834 | — |
| mcp-light | log row 1 | 94.25 | 0.743 | — |
| mcp-light | log row 2 | 94.86 | 0.876 | — |
| mcp-light | log row 5 | 96.50 | 0.939 | — |

## Regions (D64)

Boxes are `x,y,w,h` in window pixels; outside every region only the exempt areas listed are left out.

### main-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 97.58 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.26 | 0.976 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 93.76 | 0.766 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 98.70 | 0.972 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 98.98 | 0.938 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### main-vi

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 97.58 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.08 | 0.968 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 93.12 | 0.723 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 98.58 | 0.966 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 98.87 | 0.944 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### main-dark-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 97.68 | 0.974 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,699 | 241,127,614,699 | 98.23 | 0.948 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.05 | 0.971 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 97.87 | 0.942 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,788,1175,38): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### auth-types-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 97.99 | 0.987 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,699 | 241,127,614,699 | 98.23 | 0.954 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 855,89,561,699 | 855,127,561,699 | 98.97 | 0.978 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,788,1175,38): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### editor-details-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 97.02 | 0.953 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,699 | 241,127,614,699 | 98.43 | 0.948 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 855,89,561,699 | 855,127,561,699 | 97.81 | 0.961 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 97.64 | 0.931 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,788,1175,38): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### sidebar-ops-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 97.58 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 98.97 | 0.960 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 99.86 | 0.999 | PASS | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.12 | 0.978 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 98.32 | 0.933 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### workspace-switch-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 96.09 | 0.881 | WARN | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 82.47 | 0.771 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.57 | 0.994 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 91.69 | 0.668 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.00 | 0.989 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 100.00 | 1.000 | PASS | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### new-workspace-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 92.86 | 0.908 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.32 | 0.986 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 94.03 | 0.773 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.27 | 0.972 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.00 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay new-workspace-sheet | 381,52,640,725 | 381,52,640,725 | 99.16 | 0.981 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,140,17 + 241,777,614,11 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### onboarding-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 88.58 | 0.850 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.53 | 0.990 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 93.88 | 0.742 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 98.60 | 0.948 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |
| overlay onboarding | 481,120,440,362 | 481,120,440,362 | 97.42 | 0.934 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### error-toast-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 97.58 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,1175,350 | 241,127,1175,350 | 98.70 | 0.938 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 241,458,1175,349 | 241,477,1175,349 | 99.21 | 0.967 | PASS | 19 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 98.98 | 0.938 | WARN | not moved; the D63 colours are masked |
| overlay cards svelte-1a4yyj2 | 1033,696,360,114 | 1033,696,360,114 | 99.94 | 0.997 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,439,1175,19 + 241,807,792,3 + 1393,807,23,3 + 241,810,1175,16): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### empty-state-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 97.58 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.21 | 0.949 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 93.64 | 0.736 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 98.51 | 0.954 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 98.98 | 0.938 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### shortcut-sheet-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 94.66 | 0.930 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 100.00 | 0.999 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 94.01 | 0.772 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.77 | 0.990 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |
| overlay cheatsheet | 321,80,760,451 | 321,80,760,451 | 97.88 | 0.920 | WARN | placed on the window, not moved by D62 |
| overlay cheatsheet footer | 321,561,760,30 | 321,531,760,30 | 100.00 | 1.000 | PASS | the sheet's footer, 30 px lower in the app: the View group has one more row (D37 Show history or requests) |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### palette-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 93.01 | 0.915 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.89 | 0.997 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 94.01 | 0.772 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.49 | 0.980 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.00 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay palette | 381,110,640,189 | 381,110,640,189 | 98.58 | 0.962 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### palette-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 93.72 | 0.893 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.90 | 0.997 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 94.50 | 0.784 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.55 | 0.982 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.55 | 0.950 | PASS | not moved; the D63 colours are masked |
| overlay palette | 381,110,640,189 | 381,110,640,189 | 98.60 | 0.953 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### cookies-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 95.02 | 0.927 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 100.00 | 0.998 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 93.88 | 0.742 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.68 | 0.990 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.00 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay cookies-dialog | 311,52,780,422 | 311,52,780,422 | 97.26 | 0.913 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### cookies-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 95.86 | 0.915 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 100.00 | 0.998 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 94.37 | 0.758 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.81 | 0.991 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.55 | 0.950 | PASS | not moved; the D63 colours are masked |
| overlay cookies-dialog | 311,52,780,422 | 311,52,780,422 | 97.64 | 0.909 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### file-conflict-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 83.66 | 0.789 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.51 | 0.986 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 93.88 | 0.742 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.23 | 0.990 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |
| overlay conflict-alert | 541,140,320,347 | 541,140,320,347 | 95.91 | 0.892 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### import-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 98.75 | 0.998 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 100.00 | 1.000 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 94.01 | 0.772 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.81 | 0.990 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.00 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay import-dialog | 261,52,880,454 | 261,52,880,454 | 98.33 | 0.960 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### import-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 99.86 | 0.997 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 100.00 | 1.000 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 94.50 | 0.784 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.83 | 0.991 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.55 | 0.950 | PASS | not moved; the D63 colours are masked |
| overlay import-dialog | 261,52,880,454 | 261,52,880,454 | 98.35 | 0.949 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### drag-drop-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 98.41 | 0.894 | WARN | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 97.61 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.62 | 0.995 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 93.90 | 0.769 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 98.02 | 0.933 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.94 | 0.993 | PASS | not moved; the D63 colours are masked |
| overlay drop-import | 661,380,324,96 | 661,380,324,96 | 96.75 | 0.941 | WARN | drop icon, title and caption centred on the window area right of the sidebar, not moved by D62 |
| overlay drop-import left edge | 248,8,4,838 | 248,8,4,838 | 99.64 | 1.000 | PASS | dashed border of the overlay (inset 8 px), not moved by D62 |
| overlay drop-import right edge | 1398,8,4,838 | 1398,8,4,838 | 93.56 | 0.839 | WARN | dashed border of the overlay (inset 8 px), not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### code-snippet-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 96.91 | 0.946 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 100.00 | 1.000 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 93.88 | 0.742 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.87 | 0.991 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.00 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay snippet-dialog | 271,52,860,559 | 271,52,860,559 | 98.24 | 0.939 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### prompt-vars-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 87.78 | 0.856 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,671 | 241,127,614,671 | 99.47 | 0.982 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 241,798,614,28 | 241,798,614,28 | 93.88 | 0.742 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.19 | 0.975 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.00 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay prompt-dialog | 471,52,460,253 | 471,52,460,253 | 98.20 | 0.944 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,760,614,28 + 241,788,1175,10 + 855,798,561,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### scripts-tests-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 97.58 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,489 | 241,127,614,489 | 97.19 | 0.900 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 855,89,561,489 | 855,127,561,489 | 99.04 | 0.976 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| console | 241,616,1175,210 | 241,616,1175,210 | 98.74 | 0.962 | PASS | docked above the status bar, not moved |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 98.98 | 0.938 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,578,1175,38): the panes start 38 px higher and still end at the console, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### workspace-trust-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,470 | 0,0,241,470 | 100.00 | 1.000 | PASS | sidebar down to the Protocols rows, not moved |
| sidebar rows below Live prices | 0,498,241,302 | 0,470,241,302 | 100.00 | 1.000 | PASS | 28 px lower in the app: the fixture's `Live prices` (SSE) row under Protocols has no row on this mockup |
| sidebar foot | 0,800,241,54 | 0,800,241,54 | 100.00 | 1.000 | PASS | foot of the sidebar (Git bar, masked M10), not moved |
| url bar | 241,40,1175,49 | 241,78,1175,49 | 82.59 | 0.778 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 241,89,614,699 | 241,127,614,699 | 99.46 | 0.997 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 855,89,561,699 | 855,127,561,699 | 99.21 | 0.990 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 241,826,1175,28 | 241,826,1175,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |
| overlay trust-alert icon | 550,139,302,93 | 550,149,302,93 | 98.29 | 0.962 | PASS | top of the Alert, down to the icon: every alert sits 140 px below the window top (FileConflict artboard); the WorkspaceTrust artboard puts this one 150 px down over its 64 px tile, 8 px shorter than the D61 app icon |
| overlay trust-alert | 550,240,302,282 | 550,242,302,282 | 96.48 | 0.922 | WARN | the Alert from its title down: 2 px higher in the app, which starts the alert 10 px higher with a D61 icon 8 px taller |

Exempt — toolbar + tab bar (app 241,0,1175,40; ref 241,0,1175,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 241,788,1175,38): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — Live prices row (app 0,470,241,28; ref 0,772,241,28): app: the `Live prices` (SSE) row the M7A fixture adds under Protocols, no row on this mockup; mockup: the empty sidebar space that row takes in the app

### grpc-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,854 | 0,0,241,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| toolbar | 241,0,1175,40 | 241,0,1175,40 | 100.00 | 1.000 | PASS | header strip, masked (M7B-D42): the app toolbar is the 40 px tab row (D62) |
| request line URL | 287,40,560,49 | 331,44,560,49 | 90.49 | 0.840 | WARN | URL field, its own boxes (D64): 44 px further left in the app, after the GRPC kind badge (AC-22.d) where the mockup draws a kind pop-up; 4 px higher (D62) |
| request line method and Invoke | 862,40,361,49 | 1044,44,361,49 | 89.86 | 0.851 | WARN | method pop-up and Invoke, their own boxes (D64): 182 px further left in the app, the Reflection / .proto files switch follows them on its line (M7B-D42) |
| services | 241,89,240,733 | 241,93,240,733 | 98.91 | 0.968 | PASS | Services aside, 4 px higher in the app (D62) |
| message tabs | 481,89,467,36 | 481,93,467,36 | 100.00 | 1.000 | PASS | Message / Metadata / Auth tabs, 4 px higher in the app (D62) |
| message editor | 481,125,467,669 | 481,127,467,669 | 99.34 | 0.960 | PASS | message editor, its own boxes (D64): 4 px higher (D62) and its first line 2 px nearer the tabs, the CodeMirror content padding (4 px) shared with the HTTP body editors against the mockup's 6 px |
| message foot | 481,798,467,28 | 481,826,467,28 | 95.08 | 0.833 | WARN | message type and Fill with example, pinned to the bottom of the pane (above the app status bar) |
| results tabs | 948,89,468,36 | 948,93,468,36 | 96.04 | 0.882 | WARN | Messages / Trailers / Timeline tabs and the status, 4 px higher in the app (D62) |
| results head | 948,125,468,24 | 948,129,468,24 | 98.95 | 0.997 | PASS | message table head, 4 px higher in the app (D62) |
| results row 1 | 948,151,468,26 | 948,153,468,26 | 89.80 | 0.811 | WARN | message row 1, its own box (D64): the app's rows are 28 px (the --row-h-log token, M7A-D53), the mockup's 26 |
| results row 2 | 948,179,468,26 | 948,179,468,26 | 93.50 | 0.970 | WARN | message row 2, its own box (D64): the app's rows are 28 px (the --row-h-log token, M7A-D53), the mockup's 26 |
| results row 3 | 948,207,468,26 | 948,205,468,26 | 93.65 | 0.970 | WARN | message row 3, its own box (D64): the app's rows are 28 px (the --row-h-log token, M7A-D53), the mockup's 26 |
| results row 4 | 948,235,468,26 | 948,231,468,26 | 95.87 | 0.922 | WARN | message row 4, its own box (D64): the app's rows are 28 px (the --row-h-log token, M7A-D53), the mockup's 26 |
| results rest | 948,262,468,560 | 948,257,468,560 | 100.00 | 1.000 | PASS | empty message table under the rows, its own box (D64) |

Exempt — mockup header remainder (ref 241,40,1175,4): the 4 px of the mockup's 44 px header below the app's 40 px tab row (masked header, M7B-D42, D62)

Exempt — status bar (app 241,826,1175,28): the app status bar: the mockup panes run to the window foot, so it has no counterpart (D62 frees the 4 px above it)

Exempt — pane height freed by D62 (app 241,822,240,4 + 481,794,467,4 + 948,822,468,4): the panes start 4 px higher and end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — pane foot under the status bar (ref 241,826,240,28 + 481,798,467,28 + 948,826,468,28): the mockup pane rows level with the app status bar (the empty foot of the aside and results, the editor rows above its foot)

Exempt — kind badge (app 241,40,46,49; ref 241,44,90,49): kind on the request line: the app shows the GRPC kind badge with its tooltip (AC-22.d), the mockup a gRPC kind pop-up

Exempt — URL tail (app 847,40,15,49; ref 891,44,153,49): URL field tail: the field is shorter in the app (the Reflection / .proto files switch shares its line, M7B-D42), so its end and the gap before the method have no counterpart

Exempt — source switch (app 1223,40,193,49; ref 1405,44,11,49): Reflection / .proto files switch on the app request line, from the mockup header (M7B-D42); the mockup line ends after Invoke

Exempt — message table rows (app 948,149,468,2 + 948,177,468,2 + 948,205,468,2 + 948,233,468,2 + 948,261,468,1; ref 948,817,468,9): message table: the app's head is 25 px (24 px and its hairline) and its rows 28 px (the --row-h-log token, M7A-D53), the mockup's 24 and 26, so 2 px of each app row and the mockup's last 9 px of empty table have no counterpart

Exempt — message editor foot (ref 481,796,467,2): message editor: its first line sits 2 px nearer the tabs in the app (CodeMirror's 4 px content padding against the mockup's 6 px), so the mockup editor's last 2 px have no counterpart

### mcp-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,241,854 | 0,0,241,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| toolbar | 241,0,1175,40 | 241,0,1175,40 | 100.00 | 1.000 | PASS | header strip, masked (M7B-D42): the app toolbar is the 40 px tab row (D62) |
| request line transport and command | 241,40,455,49 | 241,44,455,49 | 88.96 | 0.785 | WARN | transport switch and the start of the command field, 4 px higher in the app (D62); the field is shorter in the app, so its text ends earlier in `…` |
| request line Restart | 736,40,79,49 | 1328,44,79,49 | 95.38 | 0.988 | WARN | Restart, its own box (D64): 592 px further left in the app, where the command field is shorter: Disconnect (M7B-D74), the status pill and the Tools / Resources / Prompts switch (M7B-D42) follow it on its line |
| tools | 241,89,250,733 | 241,93,250,733 | 99.05 | 0.974 | PASS | tool filter and list, 4 px higher in the app (D62) |
| call bar | 491,89,482,36 | 491,93,482,36 | 98.02 | 0.997 | PASS | tool name and Call Tool, 4 px higher in the app (D62) |
| call form | 491,125,482,169 | 491,129,482,169 | 95.03 | 0.834 | WARN | argument form, 4 px higher in the app (D62) |
| call result head | 491,294,482,37 | 491,299,482,37 | 100.00 | 0.997 | PASS | Result heading and the top of its box, its own boxes (D64): 5 px higher in the app, its form 1 px shorter (no rule above the first row) |
| call result rest | 491,529,482,293 | 491,401,482,293 | 100.00 | 1.000 | PASS | empty call pane under the result box, its own boxes (D64): the box ends 128 px lower in the app (its 9 result lines against the mockup's 3) |
| log bar | 973,89,443,36 | 973,93,443,36 | 98.50 | 0.996 | PASS | JSON-RPC title and message count, 4 px higher in the app (D62) |
| log head | 973,125,443,24 | 973,129,443,24 | 98.44 | 0.994 | PASS | log table head, 4 px higher in the app (D62) |
| log row 1 | 973,151,443,26 | 973,153,443,26 | 94.25 | 0.743 | WARN | log row 1, its own box (D64): the app's rows are 28 px (the --row-h-log token, M7A-D53), the mockup's 26 |
| log row 2 | 973,179,443,26 | 973,179,443,26 | 94.86 | 0.876 | WARN | log row 2, its own box (D64): the app's rows are 28 px (the --row-h-log token, M7A-D53), the mockup's 26 |
| log row 3 | 973,207,443,26 | 973,205,443,26 | 98.07 | 0.984 | PASS | log row 3, its own box (D64): the app's rows are 28 px (the --row-h-log token, M7A-D53), the mockup's 26 |
| log row 4 | 973,235,443,26 | 973,231,443,26 | 100.00 | 1.000 | PASS | log row 4, its own box (D64): the app's rows are 28 px (the --row-h-log token, M7A-D53), the mockup's 26 |
| log row 5 | 973,263,443,26 | 973,257,443,26 | 96.50 | 0.939 | WARN | log row 5, its own box (D64): the app's rows are 28 px (the --row-h-log token, M7A-D53), the mockup's 26 |
| log rest | 973,290,443,532 | 973,283,443,532 | 99.91 | 0.992 | PASS | empty log under the rows, its own box (D64) |

Exempt — mockup header remainder (ref 241,40,1175,4): the 4 px of the mockup's 44 px header below the app's 40 px tab row (masked header, M7B-D42, D62)

Exempt — status bar (app 241,826,1175,28): the app status bar: the mockup panes run to the window foot, so it has no counterpart (D62 frees the 4 px above it)

Exempt — pane height freed by D62 (app 241,822,1175,4): the panes start 4 px higher and end at the status bar, so their last rows have no mockup counterpart (D62)

Exempt — pane foot under the status bar (ref 241,826,1175,28): the empty mockup pane rows level with the app status bar

Exempt — command field tail (app 696,40,40,49; ref 696,44,632,49): command field: shorter in the app (Disconnect, the status pill and the capability switch share its line, M7B-D74, M7B-D42), so the command ends in `…` there (its title holds it whole, AC-24.b) and its tail and the gap before Restart have no counterpart

Exempt — Disconnect (app 815,40,105,49): Disconnect beside Restart while connected, not on the mockup (M7B-D74)

Exempt — status and capability switch (app 920,40,496,49; ref 1407,44,9,49): status pill and Tools / Resources / Prompts switch on the app request line, from the mockup header (M7B-D42); the mockup line ends after Restart

Exempt — form foot (ref 491,298,482,1): the mockup form is 1 px taller (a rule above its first row), so its last row of pixels has no counterpart

Exempt — log rows (app 973,149,443,2 + 973,177,443,2 + 973,205,443,2 + 973,233,443,2 + 973,261,443,2 + 973,289,443,1; ref 973,815,443,11): log table: the app's head is 25 px (24 px and its hairline) and its rows 28 px (the --row-h-log token, M7A-D53), the mockup's 24 and 26, so 2 px of each app row and the mockup's last 11 px of empty log have no counterpart

Exempt — result body (app 491,331,482,198; ref 491,336,482,65): result body: the tool's answer as the engine returns it, pretty-printed JSON on 9 lines (serde_json::to_string_pretty); the mockup hand-wraps the same answer on 3 lines, so the lines have no line-for-line counterpart

Exempt — call pane foot (ref 491,694,482,132): the mockup call pane under its shorter result box: the app box ends 128 px lower, so these empty rows have no counterpart
