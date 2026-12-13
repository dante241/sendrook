# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-13.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `43a6f3a47f57b86de3abd4b9f04052e79862ca766d8e87cfc2e6439c52e82b65`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| main-light | 1024×700 | 0 | [main-light-1024x700.png](main-light-1024x700.png) |
| main-light | 1285×810 | 0 | [main-light-1285x810.png](main-light-1285x810.png) |
| main-light | 1600×1000 | 0 | [main-light-1600x1000.png](main-light-1600x1000.png) |
| main-dark | 1024×700 | 0 | [main-dark-1024x700.png](main-dark-1024x700.png) |
| main-dark | 1285×810 | 0 | [main-dark-1285x810.png](main-dark-1285x810.png) |
| main-dark | 1600×1000 | 0 | [main-dark-1600x1000.png](main-dark-1600x1000.png) |
| main-vi | 1024×700 | 0 | [main-vi-1024x700.png](main-vi-1024x700.png) |
| main-vi | 1285×810 | 0 | [main-vi-1285x810.png](main-vi-1285x810.png) |
| main-vi | 1600×1000 | 0 | [main-vi-1600x1000.png](main-vi-1600x1000.png) |
| editor-details | 1024×700 | 0 | [editor-details-1024x700.png](editor-details-1024x700.png) |
| editor-details | 1285×810 | 0 | [editor-details-1285x810.png](editor-details-1285x810.png) |
| editor-details | 1600×1000 | 0 | [editor-details-1600x1000.png](editor-details-1600x1000.png) |
| auth-types | 1024×700 | 0 | [auth-types-1024x700.png](auth-types-1024x700.png) |
| auth-types | 1285×810 | 0 | [auth-types-1285x810.png](auth-types-1285x810.png) |
| auth-types | 1600×1000 | 0 | [auth-types-1600x1000.png](auth-types-1600x1000.png) |
| environments | 1024×700 | 0 | [environments-1024x700.png](environments-1024x700.png) |
| environments | 1285×810 | 0 | [environments-1285x810.png](environments-1285x810.png) |
| environments | 1600×1000 | 0 | [environments-1600x1000.png](environments-1600x1000.png) |
| settings | 1024×700 | 0 | [settings-1024x700.png](settings-1024x700.png) |
| settings | 1285×810 | 0 | [settings-1285x810.png](settings-1285x810.png) |
| settings | 1600×1000 | 0 | [settings-1600x1000.png](settings-1600x1000.png) |
| docs | 1024×700 | 0 | [docs-1024x700.png](docs-1024x700.png) |
| docs | 1285×810 | 0 | [docs-1285x810.png](docs-1285x810.png) |
| docs | 1600×1000 | 0 | [docs-1600x1000.png](docs-1600x1000.png) |
| console | 1024×700 | 0 | [console-1024x700.png](console-1024x700.png) |
| console | 1285×810 | 0 | [console-1285x810.png](console-1285x810.png) |
| console | 1600×1000 | 0 | [console-1600x1000.png](console-1600x1000.png) |
| import | 1024×700 | 0 | [import-1024x700.png](import-1024x700.png) |
| import | 1285×810 | 0 | [import-1285x810.png](import-1285x810.png) |
| import | 1600×1000 | 0 | [import-1600x1000.png](import-1600x1000.png) |
| cookies | 1024×700 | 0 | [cookies-1024x700.png](cookies-1024x700.png) |
| cookies | 1285×810 | 0 | [cookies-1285x810.png](cookies-1285x810.png) |
| cookies | 1600×1000 | 0 | [cookies-1600x1000.png](cookies-1600x1000.png) |
| workspace-switch | 1024×700 | 0 | [workspace-switch-1024x700.png](workspace-switch-1024x700.png) |
| workspace-switch | 1285×810 | 0 | [workspace-switch-1285x810.png](workspace-switch-1285x810.png) |
| workspace-switch | 1600×1000 | 0 | [workspace-switch-1600x1000.png](workspace-switch-1600x1000.png) |
| history | 1024×700 | 0 | [history-1024x700.png](history-1024x700.png) |
| history | 1285×810 | 0 | [history-1285x810.png](history-1285x810.png) |
| history | 1600×1000 | 0 | [history-1600x1000.png](history-1600x1000.png) |
| settings-data | 1024×700 | 0 | [settings-data-1024x700.png](settings-data-1024x700.png) |
| settings-data | 1285×810 | 0 | [settings-data-1285x810.png](settings-data-1285x810.png) |
| settings-data | 1600×1000 | 0 | [settings-data-1600x1000.png](settings-data-1600x1000.png) |
| save-to-collection | 1024×700 | 0 | [save-to-collection-1024x700.png](save-to-collection-1024x700.png) |
| save-to-collection | 1285×810 | 0 | [save-to-collection-1285x810.png](save-to-collection-1285x810.png) |
| save-to-collection | 1600×1000 | 0 | [save-to-collection-1600x1000.png](save-to-collection-1600x1000.png) |
| save-to-collection-vi | 1024×700 | 0 | [save-to-collection-vi-1024x700.png](save-to-collection-vi-1024x700.png) |
| save-to-collection-vi | 1285×810 | 0 | [save-to-collection-vi-1285x810.png](save-to-collection-vi-1285x810.png) |
| save-to-collection-vi | 1600×1000 | 0 | [save-to-collection-vi-1600x1000.png](save-to-collection-vi-1600x1000.png) |
| drag-drop | 1024×700 | 0 | [drag-drop-1024x700.png](drag-drop-1024x700.png) |
| drag-drop | 1285×810 | 0 | [drag-drop-1285x810.png](drag-drop-1285x810.png) |
| drag-drop | 1600×1000 | 0 | [drag-drop-1600x1000.png](drag-drop-1600x1000.png) |
| scripts-tests | 1024×700 | 0 | [scripts-tests-1024x700.png](scripts-tests-1024x700.png) |
| scripts-tests | 1285×810 | 0 | [scripts-tests-1285x810.png](scripts-tests-1285x810.png) |
| scripts-tests | 1600×1000 | 0 | [scripts-tests-1600x1000.png](scripts-tests-1600x1000.png) |
| workspace-trust | 1024×700 | 0 | [workspace-trust-1024x700.png](workspace-trust-1024x700.png) |
| workspace-trust | 1285×810 | 0 | [workspace-trust-1285x810.png](workspace-trust-1285x810.png) |
| workspace-trust | 1600×1000 | 0 | [workspace-trust-1600x1000.png](workspace-trust-1600x1000.png) |
| scripts-tests-fail | 1024×700 | 0 | [scripts-tests-fail-1024x700.png](scripts-tests-fail-1024x700.png) |
| scripts-tests-fail | 1285×810 | 0 | [scripts-tests-fail-1285x810.png](scripts-tests-fail-1285x810.png) |
| scripts-tests-fail | 1600×1000 | 0 | [scripts-tests-fail-1600x1000.png](scripts-tests-fail-1600x1000.png) |
| runner | 1024×700 | 0 | [runner-1024x700.png](runner-1024x700.png) |
| runner | 1285×810 | 0 | [runner-1285x810.png](runner-1285x810.png) |
| runner | 1600×1000 | 0 | [runner-1600x1000.png](runner-1600x1000.png) |
| runner-vi | 1024×700 | 0 | [runner-vi-1024x700.png](runner-vi-1024x700.png) |
| runner-vi | 1285×810 | 0 | [runner-vi-1285x810.png](runner-vi-1285x810.png) |
| runner-vi | 1600×1000 | 0 | [runner-vi-1600x1000.png](runner-vi-1600x1000.png) |
| settings-privacy | 1024×700 | 0 | [settings-privacy-1024x700.png](settings-privacy-1024x700.png) |
| settings-privacy | 1285×810 | 0 | [settings-privacy-1285x810.png](settings-privacy-1285x810.png) |
| settings-privacy | 1600×1000 | 0 | [settings-privacy-1600x1000.png](settings-privacy-1600x1000.png) |
| loadtest | 1024×700 | 0 | [loadtest-1024x700.png](loadtest-1024x700.png) |
| loadtest | 1285×810 | 0 | [loadtest-1285x810.png](loadtest-1285x810.png) |
| loadtest | 1600×1000 | 0 | [loadtest-1600x1000.png](loadtest-1600x1000.png) |
| loadtest-vi | 1024×700 | 0 | [loadtest-vi-1024x700.png](loadtest-vi-1024x700.png) |
| loadtest-vi | 1285×810 | 0 | [loadtest-vi-1285x810.png](loadtest-vi-1285x810.png) |
| loadtest-vi | 1600×1000 | 0 | [loadtest-vi-1600x1000.png](loadtest-vi-1600x1000.png) |
| monitor-sheet | 1024×700 | 0 | [monitor-sheet-1024x700.png](monitor-sheet-1024x700.png) |
| monitor-sheet | 1285×810 | 0 | [monitor-sheet-1285x810.png](monitor-sheet-1285x810.png) |
| monitor-sheet | 1600×1000 | 0 | [monitor-sheet-1600x1000.png](monitor-sheet-1600x1000.png) |
