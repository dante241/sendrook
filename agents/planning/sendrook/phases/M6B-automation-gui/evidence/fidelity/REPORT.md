# Mockup fidelity

Written by `python3 tools/fidelity/compare.py`; captures by `tools/fidelity/capture.js`.
Gate per pair: ≥ 98 % of unmasked window pixels within 16/255 on every channel and mean grey SSIM over 16 px blocks ≥ 0.95. Masks list reason and phase; heatmaps in `diff/` hatch masked areas. A pair with regions (D64) is gated on the union of its aligned regions (app box against ref box); its row shows the union. A region under the same thresholds is a WARN, listed with its cause below the table, not a failure.
Source hash `56566f393c2c86dd` (app/ui/src + locales).

**48 / 48 pairs pass.**

| id | artboard | pixel % | SSIM | result | images | masked areas |
|---|---|---|---|---|---|---|
| main-light | Main | 99.20 | 0.974 | PASS · 3 WARN | [app](app/main-light.png) · [diff](diff/main-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| main-vi | MainVi | 99.04 | 0.968 | PASS · 3 WARN | [app](app/main-vi.png) · [diff](diff/main-vi.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| main-dark-dark | MainDark | 99.02 | 0.965 | PASS · 3 WARN | [app](app/main-dark-dark.png) · [diff](diff/main-dark-dark.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| auth-types-light | AuthTypes | 98.08 | 0.957 | PASS · 1 WARN | [app](app/auth-types-light.png) · [diff](diff/auth-types-light.png) | native window chrome ×11; M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); "Amazon Cognito · Plugin" auth type (M11); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| editor-details-light | EditorDetails | 98.66 | 0.961 | PASS · 3 WARN | [app](app/editor-details-light.png) · [diff](diff/editor-details-light.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74); URL field focus ring: the mockup draws two focused fields; the app focuses one (the header name field with its suggestions) (mockup) |
| sidebar-ops-light | SidebarOps | 98.05 | 0.969 | PASS · 3 WARN | [app](app/sidebar-ops-light.png) · [diff](diff/sidebar-ops-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| sidebar-filter-light | SidebarFilter | 98.90 | 0.959 | PASS · 3 WARN | [app](app/sidebar-filter-light.png) · [diff](diff/sidebar-filter-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65) |
| workspace-switch-light | WorkspaceSwitch | 98.39 | 0.969 | PASS · 2 WARN | [app](app/workspace-switch-light.png) · [diff](diff/workspace-switch-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): the workspace switcher moved to the status-bar chip, so its popover no longer opens from the sidebar title (mockup box of the old popover) (D39); M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the workspace switcher moved to the status-bar chip, so its popover opens above the status bar over the request pane (app box of the new chip and popover) (D39); M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); Clone Git Repository… menu item (M10); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74); D75 workspace popover: a search field over the recent workspaces, the gone folder listed disabled, Manage Workspaces…, no Clone; its rows and actions sit lower and the popover ends higher than the mockup's menu (app and mockup box) (D75) |
| welcome-light | Welcome | 98.93 | 0.985 | PASS | [app](app/welcome-light.png) · [diff](diff/welcome-light.png) | native window chrome ×9; Clone Git Repository… (M10); D61 app logo changed after the artboard (D61); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| welcome-dark | WelcomeDark | 99.50 | 0.987 | PASS | [app](app/welcome-dark.png) · [diff](diff/welcome-dark.png) | native window chrome ×9; Clone Git Repository… (M10); D61 app logo changed after the artboard (D61); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| new-workspace-light | NewWorkspace | 99.17 | 0.976 | PASS · 3 WARN | [app](app/new-workspace-light.png) · [diff](diff/new-workspace-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); new-workspace-sheet over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D66 workspace avatar colour from its name (app and mockup box) (D66); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| workspace-settings-light | WorkspaceSettings | 98.99 | 0.965 | PASS · 1 WARN | [app](app/workspace-settings-light.png) · [diff](diff/workspace-settings-light.png) | native window chrome ×6; Repository row (Open Git…) (M10); Data on this Mac: the Cookies and Secrets rows (counts not part of history; Secrets falls below the window) (NEEDS-CONFIRM); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| onboarding-light | Onboarding | 98.37 | 0.954 | PASS · 4 WARN | [app](app/onboarding-light.png) · [diff](diff/onboarding-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D61 app logo changed after the artboard (D61); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); onboarding over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| error-toast-light | ErrorToast | 99.03 | 0.960 | PASS · 3 WARN | [app](app/error-toast-light.png) · [diff](diff/error-toast-light.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); cards svelte-1a4yyj2 over the panes: scored in its own region; the panes under it sit 38 px higher (D62) (D62); cards svelte-1a4yyj2 over the panes: scored in its own region; the panes under it sit 19 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| empty-state-light | EmptyState | 98.84 | 0.954 | PASS · 4 WARN | [app](app/empty-state-light.png) · [diff](diff/empty-state-light.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| shortcut-sheet-light | ShortcutSheet | 99.02 | 0.963 | PASS · 3 WARN | [app](app/shortcut-sheet-light.png) · [diff](diff/shortcut-sheet-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); run-collection command (Run Collection..., Shift Cmd R) joins the Requests group of the shortcut sheet, a row the mockup predates (D59), pushing the rows after it down (app and mockup box) (D59); toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); cheatsheet over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D67 the inspector toggle left the toolbar for a shortcut (Option-Command-B), so the View group of the cheat sheet gains its row and the rows below move down (app and mockup box) (D67); D37 Show history or requests (Command-Y) joins the View group of the cheat sheet, so Settings moves down a row and the sheet is 30 px taller (app and mockup box) (D37); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| palette-light | CommandPalette | 99.38 | 0.980 | PASS · 3 WARN | [app](app/palette-light.png) · [diff](diff/palette-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); palette over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| palette-dark | CommandPaletteDark | 99.45 | 0.980 | PASS · 2 WARN | [app](app/palette-dark.png) · [diff](diff/palette-dark.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); palette over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| environments-light | Environments | 99.35 | 0.974 | PASS · 1 WARN | [app](app/environments-light.png) · [diff](diff/environments-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): the environment + moved from the sidebar foot to the Environments section header, so the +/- foot bar is gone and the section headers below sit lower (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): key-value tables get clearer headers and add rows: the header row is set bolder and New variable gains its + (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status bar shows in every view, so the Environments view gains it where the mockup has none (app and mockup box) (D39); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70) |
| environments-dark | EnvironmentsDark | 99.40 | 0.968 | PASS · 1 WARN | [app](app/environments-dark.png) · [diff](diff/environments-dark.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): the environment + moved from the sidebar foot to the Environments section header, so the +/- foot bar is gone and the section headers below sit lower (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): key-value tables get clearer headers and add rows: the header row is set bolder and New variable gains its + (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status bar shows in every view, so the Environments view gains it where the mockup has none (app and mockup box) (D39); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70) |
| settings-light | Settings | 98.84 | 0.963 | PASS | [app](app/settings-light.png) · [diff](diff/settings-light.png) | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| settings-dark | SettingsDark | 99.08 | 0.970 | PASS | [app](app/settings-dark.png) · [diff](diff/settings-dark.png) | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| cookies-light | Cookies | 98.69 | 0.957 | PASS · 4 WARN | [app](app/cookies-light.png) · [diff](diff/cookies-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); cookies-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| cookies-dark | CookiesDark | 98.90 | 0.956 | PASS · 3 WARN | [app](app/cookies-dark.png) · [diff](diff/cookies-dark.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); cookies-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| file-conflict-light | FileConflict | 98.27 | 0.961 | PASS · 3 WARN | [app](app/file-conflict-light.png) · [diff](diff/file-conflict-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); toolbar title and subtitle, left out over a request (the active tab names it) (D57); open-request tab row: tabs hug their labels from the left instead of sharing the width (D59); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); conflict-alert over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| import-light | Import | 99.08 | 0.975 | PASS · 2 WARN | [app](app/import-light.png) · [diff](diff/import-light.png) | native window chrome ×9; toolbar title and subtitle, left out over a request (the active tab names it) (D57); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); import-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| import-dark | ImportDark | 99.11 | 0.972 | PASS · 1 WARN | [app](app/import-dark.png) · [diff](diff/import-dark.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); import-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| drag-drop-light | DragDrop | 98.71 | 0.960 | PASS · 5 WARN | [app](app/drag-drop-light.png) · [diff](diff/drag-drop-light.png) | native window chrome ×9; M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74); drop-import overlay over the panes: scored in its own regions; the panes under it sit 38 px higher (D62) (D62); D6/D27: no parse while hovering; the overlay caption shows only the file name where the artboard adds "· Postman v2.1 · 36 requests" (app and mockup box) (M4C-D27) |
| code-snippet-light | CodeSnippet | 98.79 | 0.955 | PASS · 4 WARN | [app](app/code-snippet-light.png) · [diff](diff/code-snippet-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); snippet-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| docs-light | Docs | 98.84 | 0.973 | PASS · 1 WARN | [app](app/docs-light.png) · [diff](diff/docs-light.png) | native window chrome ×9 |
| prompt-vars-light | PromptVars | 98.93 | 0.967 | PASS · 4 WARN | [app](app/prompt-vars-light.png) · [diff](diff/prompt-vars-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); prompt-dialog over the panes: scored in its own region, its shadow left out; the panes under it sit 38 px higher (D62) (D62); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| console-light | ScriptsTests | 98.67 | 0.959 | PASS | [app](app/console-light.png) · [diff](diff/console-light.png) | native window chrome ×9; D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); D65 one selected style (accent tint, accent text, semibold) on the active request tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74) |
| ds-controls-light | DSControls | 99.39 | 0.987 | PASS | [app](app/ds-controls-light.png) · [diff](diff/ds-controls-light.png) | — |
| ds-controls-dark | DSControlsDark | 99.64 | 0.994 | PASS | [app](app/ds-controls-dark.png) · [diff](diff/ds-controls-dark.png) | — |
| ds-components-light | DSComponents | 98.59 | 0.980 | PASS | [app](app/ds-components-light.png) · [diff](diff/ds-components-light.png) | D61 app logo changed after the artboard (D61) |
| ds-components-dark | DSComponentsDark | 98.64 | 0.986 | PASS | [app](app/ds-components-dark.png) · [diff](diff/ds-components-dark.png) | D61 app logo changed after the artboard (D61) |
| ds-foundations-light | DSFoundations | 99.96 | 1.000 | PASS | [app](app/ds-foundations-light.png) · [diff](diff/ds-foundations-light.png) | D61 app logo changed after the artboard (D61) |
| ds-foundations-dark | DSFoundationsDark | 99.95 | 0.999 | PASS | [app](app/ds-foundations-dark.png) · [diff](diff/ds-foundations-dark.png) | D61 app logo changed after the artboard (D61) |
| history-light | History | 99.01 | 0.954 | PASS · 4 WARN | [app](app/history-light.png) · [diff](diff/history-light.png) | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65) |
| history-dark | HistoryDark | 99.01 | 0.956 | PASS · 4 WARN | [app](app/history-dark.png) · [diff](diff/history-dark.png) | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65) |
| settings-data-light | SettingsData | 98.88 | 0.966 | PASS · 1 WARN | [app](app/settings-data-light.png) · [diff](diff/settings-data-light.png) | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| settings-data-dark | SettingsDataDark | 99.09 | 0.972 | PASS · 1 WARN | [app](app/settings-data-dark.png) · [diff](diff/settings-data-dark.png) | native window chrome ×9; D65 one selected style (accent tint, accent text, semibold) on the selected row (app and mockup box) (D65) |
| scripts-tests-light | ScriptsTests | 98.53 | 0.952 | PASS · 3 WARN | [app](app/scripts-tests-light.png) · [diff](diff/scripts-tests-light.png) | native window chrome ×9; Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); D65 one selected style (accent tint, accent text, semibold) on the segmented control (its selected segment is semibold, so its labels reflow) (app and mockup box) (D65) |
| workspace-trust-light | WorkspaceTrust | 98.27 | 0.970 | PASS · 2 WARN | [app](app/workspace-trust-light.png) · [diff](diff/workspace-trust-light.png) | native window chrome ×9; D64: assertion table follows the ScriptsTests artboard; the WorkspaceTrust artboard draws an older three-column table behind the backdrop (D64); M5B D39 (user UI feedback, 49fe68e): request section tabs drop their row counts (Params 1, Headers 5, Settings 1) and keep the dot room, so the tabs after a count sit left of the mockup's; the selected tab carries the --sel-mark ring (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): response tabs drop their row counts (Headers 5, Cookies 2), so the tabs after a count sit left of the mockup's (app and mockup box) (D39); M5B D39 (user UI feedback, 49fe68e): the status-bar workspace chip is the workspace switcher and gains its chevron, so the environment pill and proxy label after it sit right of the mockup's (app and mockup box) (D39); Git bar at the foot of the sidebar (M10); git status letter on a sidebar row (M10); GraphQL/WebSocket/gRPC/MCP requests under Protocols (M7); Assistant toolbar button (M12); D63 status bar colours: workspace avatar and name (app and mockup box) (D63); D63 status bar colours: environment pill (app and mockup box) (D63); D63 status bar colours: proxy status dot and label (app and mockup box) (D63); D63 status bar colours: console toggle (app and mockup box) (D63); D63 status bar colours: Stack Panes moved left by the wider console toggle (app and mockup box) (D63); D70 compact sidebar: workspace avatar and name moved into the traffic-light row, no Collections header, + beside the Filter field, 28 px tree rows and tighter gaps move every sidebar element; its selected row, Collections/Environments halves and avatar follow D65, D68 and D66 (app and mockup box) (D70); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's (D73; app and mockup box) (D73); sidebar tree: a child is indented one level (16 px, was 30) and the method column is as wide as PATCH (was 40 px), so its badge and name sit left of the mockup's; on the selected row the badge keeps its method colour, mixed toward black or white to 4.5:1 on the tint, where the mockup draws it in the selected text colour (D73, D74; app and mockup box) (D74); D65 one selected style (accent tint, accent text, semibold) on the selected section or response tab (app and mockup box) (D65); trust alert over the dimmed panes: scored in its own region; the panes under it sit 38 px higher (D62) (D62); D61 app logo changed after the artboard: the Alert draws the 72 px app icon with its warning badge where the artboard has a 64 px brand tile (app and mockup box) (D61) |
| runner-light | Runner | 98.26 | 0.958 | PASS · 2 WARN | [app](app/runner-light.png) · [diff](diff/runner-light.png) | native window chrome ×9; D14, D36: the CI hint carries `--delay-request 200` so the command reproduces the run, where the artboard's line goes on with ` \` after `--iterations 3` (D14); D14, D36: the CI hint's `--data customers.csv --reporter` line follows `--delay-request 200` and has no continuation indent, where the artboard's is indented after ` \` (D14) |
| runner-dark | RunnerDark | 98.31 | 0.953 | PASS · 3 WARN | [app](app/runner-dark.png) · [diff](diff/runner-dark.png) | native window chrome ×9; D14, D36: the CI hint carries `--delay-request 200` so the command reproduces the run, where the artboard's line goes on with ` \` after `--iterations 3` (D14); D14, D36: the CI hint's `--data customers.csv --reporter` line follows `--delay-request 200` and has no continuation indent, where the artboard's is indented after ` \` (D14) |
| loadtest-light | LoadTest | 98.79 | 0.980 | PASS · 2 WARN | [app](app/loadtest-light.png) · [diff](diff/loadtest-light.png) | native window chrome ×9; D17: one `Export ▾` menu button (HTML report / JSON results) replaces the artboard's `Export HTML Report` button (D17); D54: the Save… `+` icon button at the head of `Load tests`; the artboard has no Save button (D54) |
| loadtest-dark | LoadTestDark | 98.70 | 0.980 | PASS · 2 WARN | [app](app/loadtest-dark.png) · [diff](diff/loadtest-dark.png) | native window chrome ×9; D17: one `Export ▾` menu button (HTML report / JSON results) replaces the artboard's `Export HTML Report` button (D17); D54: the Save… `+` icon button at the head of `Load tests`; the artboard has no Save button (D54) |

## WARN regions

Regions under the per-pair thresholds; their pair passes or fails on the union.

| pair | region | pixel % | SSIM | cause |
|---|---|---|---|---|
| main-light | url bar | 97.57 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| main-light | request footer | 93.93 | 0.769 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| main-light | status bar | 98.97 | 0.938 | — |
| main-vi | url bar | 97.57 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| main-vi | request footer | 93.27 | 0.737 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| main-vi | status bar | 98.86 | 0.944 | — |
| main-dark-dark | url bar | 97.67 | 0.974 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| main-dark-dark | request pane | 98.52 | 0.948 | — |
| main-dark-dark | status bar | 97.85 | 0.942 | — |
| auth-types-light | url bar | 82.49 | 0.773 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| editor-details-light | url bar | 97.03 | 0.953 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| editor-details-light | request pane | 98.69 | 0.948 | — |
| editor-details-light | status bar | 98.55 | 0.934 | — |
| sidebar-ops-light | sidebar | 88.73 | 0.965 | — |
| sidebar-ops-light | url bar | 97.57 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| sidebar-ops-light | status bar | 98.40 | 0.935 | — |
| sidebar-filter-light | url bar | 97.57 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| sidebar-filter-light | request pane | 98.37 | 0.935 | — |
| sidebar-filter-light | status bar | 98.97 | 0.938 | — |
| workspace-switch-light | url bar | 82.49 | 0.773 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| workspace-switch-light | request footer | 92.00 | 0.674 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| new-workspace-light | url bar | 92.76 | 0.911 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| new-workspace-light | request footer | 94.15 | 0.774 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| new-workspace-light | status bar | 98.99 | 0.941 | — |
| workspace-settings-light | Trust and Data on this Mac | 98.46 | 0.934 | Trust card: the mockup draws a green shield before Trusted and an ellipsis on Revoke Trust…, which acts at once in the app (no further step) |
| onboarding-light | url bar | 88.85 | 0.857 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| onboarding-light | request footer | 93.98 | 0.744 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| onboarding-light | response pane | 98.61 | 0.948 | the response empty state is centred in a pane 38 px taller (D62), so it sits 19 px lower than the mockup's |
| onboarding-light | overlay onboarding | 97.48 | 0.935 | welcome copy differs from the mockup's and Skip is a button, not a link |
| error-toast-light | url bar | 97.57 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| error-toast-light | request pane | 98.72 | 0.937 | Settings rows: Proxy and Client certificate show the app's `Not set` / `Built-in default` (sources from settings_explain) where the mockup writes `System (PAC)` / `None for httpbin.org`, `Matched by host` |
| error-toast-light | status bar | 98.97 | 0.938 | — |
| empty-state-light | url bar | 97.57 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| empty-state-light | request pane | 99.23 | 0.950 | — |
| empty-state-light | request footer | 93.80 | 0.739 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| empty-state-light | status bar | 98.97 | 0.938 | — |
| shortcut-sheet-light | url bar | 94.57 | 0.931 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| shortcut-sheet-light | request footer | 94.12 | 0.774 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| shortcut-sheet-light | overlay cheatsheet | 98.16 | 0.928 | shortcut list comes from the app's command registry (Show as code, Undo, ⌘B, Keyboard shortcuts) where the mockup lists other commands; filter field focused |
| palette-light | url bar | 92.91 | 0.914 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| palette-light | request footer | 94.12 | 0.774 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| palette-light | status bar | 98.99 | 0.941 | — |
| palette-dark | url bar | 93.61 | 0.882 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| palette-dark | request footer | 94.60 | 0.785 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| environments-light | sidebar | 98.58 | 0.917 | — |
| environments-dark | sidebar | 98.60 | 0.913 | — |
| cookies-light | url bar | 94.92 | 0.942 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| cookies-light | request footer | 93.98 | 0.744 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| cookies-light | status bar | 98.99 | 0.941 | — |
| cookies-light | overlay cookies-dialog | 97.32 | 0.913 | cookie rows sorted by domain with another row selected (fixture jar), so the detail fields differ; +/− symbol icons; Done 84 px vs 70 px |
| cookies-dark | url bar | 95.75 | 0.921 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; dimmed under the sheet |
| cookies-dark | request footer | 94.48 | 0.758 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| cookies-dark | overlay cookies-dialog | 97.69 | 0.912 | cookie rows sorted by domain with another row selected (fixture jar), so the detail fields differ; +/− symbol icons; Done 84 px vs 70 px |
| file-conflict-light | url bar | 83.73 | 0.790 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| file-conflict-light | request footer | 93.98 | 0.744 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| file-conflict-light | overlay conflict-alert | 95.82 | 0.894 | alert title weight and message copy differ from the mockup's |
| import-light | request footer | 94.12 | 0.774 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| import-light | status bar | 98.99 | 0.941 | — |
| import-dark | request footer | 94.60 | 0.785 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| drag-drop-light | sidebar | 99.25 | 0.947 | the mockup draws the native drag image (the "PUT Update user" chip) beside List users; a scripted HTML5 dragstart starts no OS drag, so the app hides its ghost once the browser would have taken it |
| drag-drop-light | url bar | 97.61 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| drag-drop-light | request footer | 94.05 | 0.772 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| drag-drop-light | response pane | 98.03 | 0.932 | Headers tab: the mockup sets header names and values in mono and shows content-length 1214; the kit Table uses the body font and the fixture echo is 356 B |
| drag-drop-light | overlay drop-import | 96.80 | 0.943 | the overlay uses the kit's arrow-down-to-line icon and the --fs-title token where the mockup inlines its own 40 px SVG (stroke 1.4) and a 15 px title |
| code-snippet-light | url bar | 97.55 | 0.965 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| code-snippet-light | request footer | 93.98 | 0.744 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| code-snippet-light | status bar | 98.99 | 0.941 | — |
| code-snippet-light | overlay snippet-dialog | 98.20 | 0.934 | language order (Rust before Python), focus ring on the selected language, note copy and Done/Copy widths |
| docs-light | sidebar | 96.73 | 0.966 | — |
| prompt-vars-light | url bar | 88.10 | 0.862 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is elsewhere (the mockup draws every field focused at once), so the app has no focus ring |
| prompt-vars-light | request footer | 93.98 | 0.744 | body footer: fixture body 156 B vs the mockup's 142 B, caret Ln/Col and the AC-19.c unresolved-variable note wording |
| prompt-vars-light | status bar | 98.99 | 0.941 | — |
| prompt-vars-light | overlay prompt-dialog | 98.36 | 0.945 | traceId field empty without the mockup's placeholder text |
| history-light | history-row tails | 93.49 | 0.719 | the app keeps the 241 px sidebar of every workspace view where the mockup's History sidebar is 300 px, so a long preview ends with an ellipsis before its status |
| history-light | compare bar A/B | 93.52 | 0.797 | AC-17.b: the picker labels show the time in the UI language's Intl format, 12-hour in English ("Today 11:04 PM · 200"), where the mockup writes "23:04"; the longer labels move the second picker and its caption |
| history-light | compare-summary | 81.01 | 0.525 | — |
| history-light | compare hint | 88.47 | 0.334 | — |
| history-dark | history-row tails | 93.68 | 0.727 | the app keeps the 241 px sidebar of every workspace view where the mockup's History sidebar is 300 px, so a long preview ends with an ellipsis before its status |
| history-dark | compare bar A/B | 93.55 | 0.831 | AC-17.b: the picker labels show the time in the UI language's Intl format, 12-hour in English ("Today 11:04 PM · 200"), where the mockup writes "23:04"; the longer labels move the second picker and its caption |
| history-dark | compare-summary | 81.03 | 0.549 | — |
| history-dark | compare hint | 88.73 | 0.346 | — |
| settings-data-light | sidebar | 96.67 | 0.903 | the shared search field is 28 px tall where the artboard's is 30, so the section rows sit 2 px higher |
| settings-data-dark | sidebar | 96.71 | 0.907 | the shared search field is 28 px tall where the artboard's is 30, so the section rows sit 2 px higher |
| scripts-tests-light | url bar | 97.57 | 0.975 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL |
| scripts-tests-light | request pane | 97.31 | 0.901 | — |
| scripts-tests-light | status bar | 98.97 | 0.938 | — |
| workspace-trust-light | url bar | 82.63 | 0.780 | URL field: the mockup shows `{{baseUrl}} /post` drawn focused; the fixture's enabled `page=1` param puts `?page=1` in the URL; here the focus is in the Alert (the mockup draws every field focused at once), so the app has no focus ring |
| workspace-trust-light | overlay trust-alert | 96.49 | 0.921 | same text, wrap and buttons; sub-pixel line offsets: the two title lines, the body's last line (requests.) and the hint's first line sit about 1 px off the artboard's, and the Alert's rounded lower corners and shadow edge differ (the app's Alert ends 10 px higher, D61 icon) |
| runner-light | setup sidebar | 97.32 | 0.907 | — |
| runner-light | toolbar | 95.58 | 0.960 | — |
| runner-dark | setup sidebar | 97.60 | 0.902 | — |
| runner-dark | toolbar | 95.72 | 0.969 | — |
| runner-dark | summary bar | 97.95 | 0.987 | — |
| loadtest-light | toolbar | 96.25 | 0.933 | — |
| loadtest-light | setup bar | 94.48 | 0.867 | — |
| loadtest-dark | toolbar | 96.92 | 0.966 | — |
| loadtest-dark | setup bar | 93.24 | 0.893 | — |

## Regions (D64)

Boxes are `x,y,w,h` in window pixels; outside every region only the exempt areas listed are left out.

### main-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.57 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.28 | 0.977 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 93.93 | 0.769 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.38 | 0.977 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.97 | 0.938 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### main-vi

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.57 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.09 | 0.968 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 93.27 | 0.737 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.21 | 0.971 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.86 | 0.944 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### main-dark-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.67 | 0.974 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,699 | 248,127,614,699 | 98.52 | 0.948 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.59 | 0.974 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 97.85 | 0.942 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,788,1168,38): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### auth-types-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 82.49 | 0.773 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,699 | 248,127,614,699 | 98.50 | 0.955 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.47 | 0.980 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,788,1168,38): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### editor-details-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.03 | 0.953 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,699 | 248,127,614,699 | 98.69 | 0.948 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 862,89,554,699 | 862,127,554,699 | 98.48 | 0.966 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.55 | 0.934 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,788,1168,38): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### sidebar-ops-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 88.73 | 0.965 | WARN | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.57 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.01 | 0.960 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 100.00 | 1.000 | PASS | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.29 | 0.979 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.40 | 0.935 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### sidebar-filter-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 99.67 | 0.975 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.57 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,699 | 248,127,614,699 | 98.37 | 0.935 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.38 | 0.977 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.97 | 0.938 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,788,1168,38): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### workspace-switch-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 98.98 | 0.958 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 82.49 | 0.773 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.59 | 0.994 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 92.00 | 0.674 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.70 | 0.993 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 100.00 | 1.000 | PASS | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### new-workspace-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 92.76 | 0.911 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.51 | 0.987 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 94.15 | 0.774 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.41 | 0.975 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.99 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay new-workspace-sheet | 388,52,640,725 | 388,52,640,725 | 99.30 | 0.983 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,140,17 + 248,777,614,11 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### workspace-settings-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,250,866 | 0,0,250,866 | 98.12 | 0.964 | PASS | workspace list, not moved |
| content above Repository | 250,0,1151,586 | 250,0,1151,586 | 99.45 | 0.977 | PASS | toolbar and the General, Request defaults and Files and Git cards, not moved |
| Trust and Data on this Mac | 250,586,1151,236 | 250,630,1151,236 | 98.46 | 0.934 | WARN | 44 px higher in the app: the Repository row (M10) above them is not built yet |

Exempt — Repository (ref 250,586,1151,44): the Repository row (M10) is not built; the app's Files and Git card ends at its last row

Exempt — below Data on this Mac (app 250,822,1151,44): the Remove from Recent card follows the History row 44 px higher; in the mockup it sits below the window, after the Cookies and Secrets rows

### onboarding-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 88.85 | 0.857 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.59 | 0.991 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 93.98 | 0.744 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 98.61 | 0.948 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |
| overlay onboarding | 488,120,440,362 | 488,120,440,362 | 97.48 | 0.935 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### error-toast-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.57 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,1168,350 | 248,127,1168,350 | 98.72 | 0.937 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 248,458,1168,349 | 248,477,1168,349 | 99.23 | 0.967 | PASS | 19 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.97 | 0.938 | WARN | not moved; the D63 colours are masked |
| overlay cards svelte-1a4yyj2 | 1040,696,360,114 | 1040,696,360,114 | 99.92 | 0.991 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,439,1168,19 + 248,807,792,3 + 1400,807,16,3 + 248,810,1168,16): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### empty-state-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.57 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.23 | 0.950 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 93.80 | 0.739 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 98.51 | 0.954 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.97 | 0.938 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### shortcut-sheet-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 94.57 | 0.931 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 100.00 | 0.999 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 94.12 | 0.774 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.77 | 0.991 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |
| overlay cheatsheet | 328,80,760,451 | 328,80,760,451 | 98.16 | 0.928 | WARN | placed on the window, not moved by D62 |
| overlay cheatsheet footer | 328,561,760,30 | 328,531,760,30 | 100.00 | 1.000 | PASS | the sheet's footer, 30 px lower in the app: the View group has one more row (D37 Show history or requests) |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### palette-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 92.91 | 0.914 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.94 | 0.999 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 94.12 | 0.774 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.59 | 0.982 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.99 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay palette | 388,110,640,189 | 388,110,640,189 | 98.93 | 0.966 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### palette-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 93.61 | 0.882 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.95 | 0.999 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 94.60 | 0.785 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.63 | 0.984 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 99.54 | 0.950 | PASS | not moved; the D63 colours are masked |
| overlay palette | 388,110,640,189 | 388,110,640,189 | 98.96 | 0.964 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### environments-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 98.58 | 0.917 | WARN | sidebar column, not moved |
| environments view | 248,40,1168,810 | 248,44,1168,810 | 99.49 | 0.985 | PASS | 4 px higher in the app: the window toolbar row is 40 px (D62), the mockup's 44 px |

Exempt — toolbar (app 248,0,1168,40; ref 248,0,1168,44): D62: the window toolbar row is 40 px in every workspace view; the mockup's is 44 px

Exempt — height freed by D62 (app 248,850,1168,4): the view starts 4 px higher and still ends at the window's foot, so its last rows have no mockup counterpart (D62)

### environments-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 98.60 | 0.913 | WARN | sidebar column, not moved |
| environments view | 248,40,1168,810 | 248,44,1168,810 | 99.54 | 0.978 | PASS | 4 px higher in the app: the window toolbar row is 40 px (D62), the mockup's 44 px |

Exempt — toolbar (app 248,0,1168,40; ref 248,0,1168,44): D62: the window toolbar row is 40 px in every workspace view; the mockup's is 44 px

Exempt — height freed by D62 (app 248,850,1168,4): the view starts 4 px higher and still ends at the window's foot, so its last rows have no mockup counterpart (D62)

### cookies-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 94.92 | 0.942 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 100.00 | 0.998 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 93.98 | 0.744 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.76 | 0.991 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.99 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay cookies-dialog | 318,52,780,422 | 318,52,780,422 | 97.32 | 0.913 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### cookies-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 95.75 | 0.921 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 100.00 | 0.998 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 94.48 | 0.758 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.88 | 0.991 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 99.54 | 0.950 | PASS | not moved; the D63 colours are masked |
| overlay cookies-dialog | 318,52,780,422 | 318,52,780,422 | 97.69 | 0.912 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### file-conflict-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 83.73 | 0.790 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.53 | 0.986 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 93.98 | 0.744 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.77 | 0.993 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |
| overlay conflict-alert | 548,140,320,347 | 548,140,320,347 | 95.82 | 0.894 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### import-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 98.80 | 0.997 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 100.00 | 1.000 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 94.12 | 0.774 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.81 | 0.993 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.99 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay import-dialog | 268,52,880,454 | 268,52,880,454 | 98.42 | 0.963 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### import-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 99.86 | 0.997 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 100.00 | 1.000 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 94.60 | 0.785 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.83 | 0.993 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 99.54 | 0.950 | PASS | not moved; the D63 colours are masked |
| overlay import-dialog | 268,52,880,454 | 268,52,880,454 | 98.41 | 0.955 | PASS | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### drag-drop-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 99.25 | 0.947 | WARN | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.61 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.65 | 0.995 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 94.05 | 0.772 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 98.03 | 0.932 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |
| overlay drop-import | 668,380,324,96 | 668,380,324,96 | 96.80 | 0.943 | WARN | drop icon, title and caption centred on the window area right of the sidebar, not moved by D62 |
| overlay drop-import left edge | 255,8,4,838 | 255,8,4,838 | 99.64 | 1.000 | PASS | dashed border of the overlay (inset 8 px), not moved by D62 |
| overlay drop-import right edge | 1405,8,4,838 | 1405,8,4,838 | 99.51 | 0.999 | PASS | dashed border of the overlay (inset 8 px), not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### code-snippet-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.55 | 0.965 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 100.00 | 1.000 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 93.98 | 0.744 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.88 | 0.994 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.99 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay snippet-dialog | 278,52,860,559 | 278,52,860,559 | 98.20 | 0.934 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### docs-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 96.73 | 0.966 | WARN | sidebar column, not moved |
| docs view | 248,40,1168,810 | 248,44,1168,810 | 99.31 | 0.974 | PASS | 4 px higher in the app: the window toolbar row is 40 px (D62), the mockup's 44 px |

Exempt — toolbar (app 248,0,1168,40; ref 248,0,1168,44): D62: the window toolbar row is 40 px in every workspace view; the mockup's is 44 px

Exempt — height freed by D62 (app 248,850,1168,4): the view starts 4 px higher and still ends at the window's foot, so its last rows have no mockup counterpart (D62)

### prompt-vars-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 88.10 | 0.862 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,671 | 248,127,614,671 | 99.55 | 0.982 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request footer | 248,798,614,28 | 248,798,614,28 | 93.98 | 0.744 | WARN | pinned to the bottom of the pane, not moved |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.45 | 0.977 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.99 | 0.941 | WARN | not moved; the D63 colours are masked |
| overlay prompt-dialog | 478,52,460,253 | 478,52,460,253 | 98.36 | 0.945 | WARN | placed on the window, not moved by D62 |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,760,614,28 + 248,788,1168,10 + 862,798,554,28): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### history-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| history-rows | 0,113,170,288 | 0,167,170,288 | 100.00 | 1.000 | PASS | sidebar list: the Today / Yesterday section headers and the five 44 px two-line rows (method, name, start of the preview), left-aligned; 54 px higher in the app (D70 sidebar head) |
| history-row tails | 170,113,78,288 | 229,167,78,288 | 93.49 | 0.719 | WARN | the end of each preview with its status, the HH:MM column at the right edge of each row and the sidebar edge; 54 px higher (D70) and 59 px left |
| sidebar list rest | 0,401,248,364 | 0,455,248,364 | 100.00 | 1.000 | PASS | empty list below the rows, 54 px higher in the app (D70 sidebar head) |
| history-footer | 0,819,248,35 | 0,819,248,35 | 99.90 | 0.990 | PASS | retention footer pinned to the bottom of the sidebar, not moved |
| compare bar A/B | 249,40,547,40 | 309,44,547,40 | 93.52 | 0.797 | WARN | Compare A with B pickers, left-aligned in the 40 px compare bar; 4 px higher in the app (D62 40 px toolbar) and 60 px left (the app keeps the 241 px sidebar of every workspace view, the mockup's History sidebar is 300.5 px) |
| compare bar part/layout | 856,40,560,40 | 856,44,560,40 | 99.84 | 0.992 | PASS | Body / Headers and Unified / Side by Side, right-aligned in the compare bar; 4 px higher in the app (D62) |
| history-compare-rows | 249,80,1107,221 | 309,84,1107,221 | 99.76 | 0.997 | PASS | the Unified diff rows (line numbers, − / + rows on their red / green tint), from just right of the sidebar edge; 4 px higher (D62) and 60 px left (the app keeps the 241 px sidebar of every workspace view, the mockup's History sidebar is 300.5 px); boxes from the DOM: app rows at x 247.55, mockup rows at x 307.5 |
| compare pane rest | 249,301,1107,521 | 309,305,1107,521 | 99.56 | 0.970 | PASS | empty diff pane below the rows; 4 px higher (D62) and 60 px left |
| compare-summary | 249,826,547,28 | 309,826,547,28 | 81.01 | 0.525 | WARN | footer "+2 −2", left-aligned, pinned to the bottom; 60 px left |
| compare hint | 856,826,560,28 | 856,826,560,28 | 88.47 | 0.334 | WARN | footer hint, right-aligned, pinned to the bottom, not moved |

Exempt — sidebar head (app 0,0,248,113; ref 0,0,307,167): D70: the app's sidebar head (workspace in the traffic-light row, history search, the three-way Collections / Environments / History switcher) replaces the mockup's traffic-light row, workspace header, search field and switcher

Exempt — mockup sidebar width (ref 170,167,59,288 + 248,455,59,399): the app keeps the 241 px sidebar of every workspace view, the mockup's History sidebar is 300 px; the rows' middle and the wider list and footer have no app counterpart

Exempt — sidebar height freed by D70 (app 0,765,248,54): the list starts 54 px higher and the footer stays at the bottom, so its last 54 px have no mockup counterpart

Exempt — toolbar (app 248,0,1168,40; ref 307,0,1109,44): D62: the window toolbar row is 40 px in every workspace view; the mockup's is 44 px

Exempt — content width (app 796,40,60,40 + 1356,80,60,742 + 796,826,60,28): the content is 60 px wider in the app (the app keeps the 241 px sidebar of every workspace view, the mockup's History sidebar is 300.5 px): the gap between the left- and right-aligned groups of the bars and the right end of the diff rows

Exempt — sidebar edge (app 248,40,1,814; ref 307,44,2,810): the sidebar's edge beside the content: it sits 59 px apart (app column 248, mockup 307: the mockup's sidebar box ends at x 307.5) while the content (glyphs, row tints) lines up 60 px apart, so the mockup has one more column (308) between edge and content

Exempt — height freed by D62 (app 248,822,1168,4): the pane starts 4 px higher and the footer stays at the bottom, so its last 4 px have no mockup counterpart (D62)

### history-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| history-rows | 0,113,170,288 | 0,167,170,288 | 99.76 | 0.999 | PASS | sidebar list: the Today / Yesterday section headers and the five 44 px two-line rows (method, name, start of the preview), left-aligned; 54 px higher in the app (D70 sidebar head) |
| history-row tails | 170,113,78,288 | 229,167,78,288 | 93.68 | 0.727 | WARN | the end of each preview with its status, the HH:MM column at the right edge of each row and the sidebar edge; 54 px higher (D70) and 59 px left |
| sidebar list rest | 0,401,248,364 | 0,455,248,364 | 100.00 | 1.000 | PASS | empty list below the rows, 54 px higher in the app (D70 sidebar head) |
| history-footer | 0,819,248,35 | 0,819,248,35 | 99.95 | 0.994 | PASS | retention footer pinned to the bottom of the sidebar, not moved |
| compare bar A/B | 249,40,547,40 | 309,44,547,40 | 93.55 | 0.831 | WARN | Compare A with B pickers, left-aligned in the 40 px compare bar; 4 px higher in the app (D62 40 px toolbar) and 60 px left (the app keeps the 241 px sidebar of every workspace view, the mockup's History sidebar is 300.5 px) |
| compare bar part/layout | 856,40,560,40 | 856,44,560,40 | 99.87 | 0.993 | PASS | Body / Headers and Unified / Side by Side, right-aligned in the compare bar; 4 px higher in the app (D62) |
| history-compare-rows | 249,80,1107,221 | 309,84,1107,221 | 99.76 | 0.997 | PASS | the Unified diff rows (line numbers, − / + rows on their red / green tint), from just right of the sidebar edge; 4 px higher (D62) and 60 px left (the app keeps the 241 px sidebar of every workspace view, the mockup's History sidebar is 300.5 px); boxes from the DOM: app rows at x 247.55, mockup rows at x 307.5 |
| compare pane rest | 249,301,1107,521 | 309,305,1107,521 | 99.57 | 0.970 | PASS | empty diff pane below the rows; 4 px higher (D62) and 60 px left |
| compare-summary | 249,826,547,28 | 309,826,547,28 | 81.03 | 0.549 | WARN | footer "+2 −2", left-aligned, pinned to the bottom; 60 px left |
| compare hint | 856,826,560,28 | 856,826,560,28 | 88.73 | 0.346 | WARN | footer hint, right-aligned, pinned to the bottom, not moved |

Exempt — sidebar head (app 0,0,248,113; ref 0,0,307,167): D70: the app's sidebar head (workspace in the traffic-light row, history search, the three-way Collections / Environments / History switcher) replaces the mockup's traffic-light row, workspace header, search field and switcher

Exempt — mockup sidebar width (ref 170,167,59,288 + 248,455,59,399): the app keeps the 241 px sidebar of every workspace view, the mockup's History sidebar is 300 px; the rows' middle and the wider list and footer have no app counterpart

Exempt — sidebar height freed by D70 (app 0,765,248,54): the list starts 54 px higher and the footer stays at the bottom, so its last 54 px have no mockup counterpart

Exempt — toolbar (app 248,0,1168,40; ref 307,0,1109,44): D62: the window toolbar row is 40 px in every workspace view; the mockup's is 44 px

Exempt — content width (app 796,40,60,40 + 1356,80,60,742 + 796,826,60,28): the content is 60 px wider in the app (the app keeps the 241 px sidebar of every workspace view, the mockup's History sidebar is 300.5 px): the gap between the left- and right-aligned groups of the bars and the right end of the diff rows

Exempt — sidebar edge (app 248,40,1,814; ref 307,44,2,810): the sidebar's edge beside the content: it sits 59 px apart (app column 248, mockup 307: the mockup's sidebar box ends at x 307.5) while the content (glyphs, row tints) lines up 60 px apart, so the mockup has one more column (308) between edge and content

Exempt — height freed by D62 (app 248,822,1168,4): the pane starts 4 px higher and the footer stays at the bottom, so its last 4 px have no mockup counterpart (D62)

### settings-data-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,223,560 | 0,0,223,560 | 96.67 | 0.903 | WARN | sections and search, not moved |
| Data folder to Responses kept | 223,0,597,192 | 223,0,597,192 | 99.51 | 0.983 | PASS | toolbar and the rows above the body size row, not moved |
| Cookies and Clear history | 223,236,597,94 | 223,192,597,94 | 99.83 | 0.993 | PASS | 44 px lower in the app, below the Response body kept row (D20) |
| pane below the card | 223,330,597,230 | 223,286,597,230 | 99.83 | 0.994 | PASS | 44 px lower in the app, below the Response body kept row (D20) |

Exempt — Response body kept row (app 223,192,597,44; ref 223,516,597,44): D20: the app keeps a body size limit row the artboard has no counterpart for; the pane below moves down by it

### settings-data-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,223,560 | 0,0,223,560 | 96.71 | 0.907 | WARN | sections and search, not moved |
| Data folder to Responses kept | 223,0,597,192 | 223,0,597,192 | 100.00 | 0.996 | PASS | toolbar and the rows above the body size row, not moved |
| Cookies and Clear history | 223,236,597,94 | 223,192,597,94 | 99.90 | 0.994 | PASS | 44 px lower in the app, below the Response body kept row (D20) |
| pane below the card | 223,330,597,230 | 223,286,597,230 | 100.00 | 0.998 | PASS | 44 px lower in the app, below the Response body kept row (D20) |

Exempt — Response body kept row (app 223,192,597,44; ref 223,516,597,44): D20: the app keeps a body size limit row the artboard has no counterpart for; the pane below moves down by it

### scripts-tests-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 97.57 | 0.975 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,489 | 248,127,614,489 | 97.31 | 0.901 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 862,89,554,489 | 862,127,554,489 | 99.37 | 0.976 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| console | 248,616,1168,210 | 248,616,1168,210 | 98.67 | 0.961 | PASS | docked above the status bar, not moved |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 98.97 | 0.938 | WARN | not moved; the D63 colours are masked |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,578,1168,38): the panes start 38 px higher and still end at the console, so their last rows have no mockup counterpart (D62)

### workspace-trust-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 100.00 | 1.000 | PASS | sidebar column, not moved |
| url bar | 248,40,1168,49 | 248,78,1168,49 | 82.63 | 0.780 | WARN | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| request pane | 248,89,614,699 | 248,127,614,699 | 99.50 | 0.997 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| response pane | 862,89,554,699 | 862,127,554,699 | 99.78 | 0.993 | PASS | 38 px higher in the app: the request tabs joined the toolbar row (D62) |
| status bar | 248,826,1168,28 | 248,826,1168,28 | 99.98 | 1.000 | PASS | not moved; the D63 colours are masked |
| overlay trust-alert icon | 557,139,302,93 | 557,149,302,93 | 98.27 | 0.971 | PASS | top of the Alert, down to the icon: every alert sits 140 px below the window top (FileConflict artboard); the WorkspaceTrust artboard puts this one 150 px down over its 64 px tile, 8 px shorter than the D61 app icon |
| overlay trust-alert | 557,240,302,282 | 557,242,302,282 | 96.49 | 0.921 | WARN | the Alert from its title down: 2 px higher in the app, which starts the alert 10 px higher with a D61 icon 8 px taller |

Exempt — toolbar + tab bar (app 248,0,1168,40; ref 248,0,1168,78): D62: the request tabs joined the toolbar row (40 px); the mockup has a 44 px toolbar and a 34 px tab bar

Exempt — pane height freed by D62 (app 248,788,1168,38): the panes start 38 px higher and still end at the status bar, so their last rows have no mockup counterpart (D62)

### runner-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| setup sidebar | 0,0,308,854 | 0,0,308,854 | 97.32 | 0.907 | WARN | run order, settings and the CI hint, not moved |
| toolbar | 308,0,1108,44 | 308,0,1108,44 | 95.58 | 0.960 | WARN | run title and subtitle, the segmented control and the toolbar buttons, not moved |
| summary bar | 308,44,1108,40 | 308,44,1108,40 | 98.25 | 0.987 | PASS | run summary under the toolbar, not moved |
| results table | 308,84,1108,206 | 308,84,1108,206 | 98.31 | 0.975 | PASS | iteration groups and request rows with the selected 404 row, not moved |
| detail card | 308,290,1108,564 | 308,290,1108,564 | 98.83 | 0.971 | PASS | detail card of the selected result and the pane below it, not moved |

### runner-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| setup sidebar | 0,0,308,854 | 0,0,308,854 | 97.60 | 0.902 | WARN | run order, settings and the CI hint, not moved |
| toolbar | 308,0,1108,44 | 308,0,1108,44 | 95.72 | 0.969 | WARN | run title and subtitle, the segmented control and the toolbar buttons, not moved |
| summary bar | 308,44,1108,40 | 308,44,1108,40 | 97.95 | 0.987 | WARN | run summary under the toolbar, not moved |
| results table | 308,84,1108,206 | 308,84,1108,206 | 98.32 | 0.955 | PASS | iteration groups and request rows with the selected 404 row, not moved |
| detail card | 308,290,1108,564 | 308,290,1108,564 | 98.81 | 0.970 | PASS | detail card of the selected result and the pane below it, not moved |

### loadtest-light

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 99.45 | 0.985 | PASS | saved load tests, monitors and reports, not moved |
| toolbar | 248,0,1168,44 | 248,0,1168,44 | 96.25 | 0.933 | WARN | title, subtitle, Export and Start, not moved |
| setup bar | 248,44,1168,44 | 248,44,1168,44 | 94.48 | 0.867 | WARN | virtual users, target rate, duration, ramp-up and the remote target warning, not moved |
| stats | 248,88,1168,80 | 248,88,1168,80 | 98.28 | 0.986 | PASS | the five stats cells p50, p95, p99, throughput and errors, not moved |
| chart | 248,168,1168,281 | 248,168,1168,281 | 99.03 | 0.986 | PASS | the Latency card with its legend and line chart, not moved |
| monitors | 248,449,1168,405 | 248,449,1168,405 | 99.15 | 0.990 | PASS | the Monitors heading, caption, New Monitor… and the table, with the empty pane below, not moved |

### loadtest-dark

| region | app box | ref box | pixel % | SSIM | result | why a region |
|---|---|---|---|---|---|---|
| sidebar | 0,0,248,854 | 0,0,248,854 | 99.47 | 0.989 | PASS | saved load tests, monitors and reports, not moved |
| toolbar | 248,0,1168,44 | 248,0,1168,44 | 96.92 | 0.966 | WARN | title, subtitle, Export and Start, not moved |
| setup bar | 248,44,1168,44 | 248,44,1168,44 | 93.24 | 0.893 | WARN | virtual users, target rate, duration, ramp-up and the remote target warning, not moved |
| stats | 248,88,1168,80 | 248,88,1168,80 | 98.16 | 0.979 | PASS | the five stats cells p50, p95, p99, throughput and errors, not moved |
| chart | 248,168,1168,281 | 248,168,1168,281 | 98.84 | 0.982 | PASS | the Latency card with its legend and line chart, not moved |
| monitors | 248,449,1168,405 | 248,449,1168,405 | 99.14 | 0.986 | PASS | the Monitors heading, caption, New Monitor… and the table, with the empty pane below, not moved |
