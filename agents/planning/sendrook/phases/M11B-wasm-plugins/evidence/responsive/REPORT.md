# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-16.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `7f40e1b966cc1ce63c9aa9aadf69f3fe1695870256777a71713632d672d96496`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| extensions | 1024×700 | 0 | [extensions-1024x700.png](extensions-1024x700.png) |
| extensions | 1285×810 | 0 | [extensions-1285x810.png](extensions-1285x810.png) |
| extensions | 1600×1000 | 0 | [extensions-1600x1000.png](extensions-1600x1000.png) |
| extensions-vi | 1024×700 | 0 | [extensions-vi-1024x700.png](extensions-vi-1024x700.png) |
| extensions-vi | 1285×810 | 0 | [extensions-vi-1285x810.png](extensions-vi-1285x810.png) |
| extensions-vi | 1600×1000 | 0 | [extensions-vi-1600x1000.png](extensions-vi-1600x1000.png) |
| extensions-preview | 1024×700 | 0 | [extensions-preview-1024x700.png](extensions-preview-1024x700.png) |
| extensions-preview | 1285×810 | 0 | [extensions-preview-1285x810.png](extensions-preview-1285x810.png) |
| extensions-preview | 1600×1000 | 0 | [extensions-preview-1600x1000.png](extensions-preview-1600x1000.png) |
| extensions-preview-vi | 1024×700 | 0 | [extensions-preview-vi-1024x700.png](extensions-preview-vi-1024x700.png) |
| extensions-preview-vi | 1285×810 | 0 | [extensions-preview-vi-1285x810.png](extensions-preview-vi-1285x810.png) |
| extensions-preview-vi | 1600×1000 | 0 | [extensions-preview-vi-1600x1000.png](extensions-preview-vi-1600x1000.png) |
| extensions-template | 1024×700 | 0 | [extensions-template-1024x700.png](extensions-template-1024x700.png) |
| extensions-template | 1285×810 | 0 | [extensions-template-1285x810.png](extensions-template-1285x810.png) |
| extensions-template | 1600×1000 | 0 | [extensions-template-1600x1000.png](extensions-template-1600x1000.png) |
| extensions-template-vi | 1024×700 | 0 | [extensions-template-vi-1024x700.png](extensions-template-vi-1024x700.png) |
| extensions-template-vi | 1285×810 | 0 | [extensions-template-vi-1285x810.png](extensions-template-vi-1285x810.png) |
| extensions-template-vi | 1600×1000 | 0 | [extensions-template-vi-1600x1000.png](extensions-template-vi-1600x1000.png) |
| extensions-no-plugins | 1024×700 | 0 | [extensions-no-plugins-1024x700.png](extensions-no-plugins-1024x700.png) |
| extensions-no-plugins | 1285×810 | 0 | [extensions-no-plugins-1285x810.png](extensions-no-plugins-1285x810.png) |
| extensions-no-plugins | 1600×1000 | 0 | [extensions-no-plugins-1600x1000.png](extensions-no-plugins-1600x1000.png) |
| extensions-no-plugins-vi | 1024×700 | 0 | [extensions-no-plugins-vi-1024x700.png](extensions-no-plugins-vi-1024x700.png) |
| extensions-no-plugins-vi | 1285×810 | 0 | [extensions-no-plugins-vi-1285x810.png](extensions-no-plugins-vi-1285x810.png) |
| extensions-no-plugins-vi | 1600×1000 | 0 | [extensions-no-plugins-vi-1600x1000.png](extensions-no-plugins-vi-1600x1000.png) |
| auth-plugin-missing | 1024×700 | 0 | [auth-plugin-missing-1024x700.png](auth-plugin-missing-1024x700.png) |
| auth-plugin-missing | 1285×810 | 0 | [auth-plugin-missing-1285x810.png](auth-plugin-missing-1285x810.png) |
| auth-plugin-missing | 1600×1000 | 0 | [auth-plugin-missing-1600x1000.png](auth-plugin-missing-1600x1000.png) |
| auth-plugin-missing-vi | 1024×700 | 0 | [auth-plugin-missing-vi-1024x700.png](auth-plugin-missing-vi-1024x700.png) |
| auth-plugin-missing-vi | 1285×810 | 0 | [auth-plugin-missing-vi-1285x810.png](auth-plugin-missing-vi-1285x810.png) |
| auth-plugin-missing-vi | 1600×1000 | 0 | [auth-plugin-missing-vi-1600x1000.png](auth-plugin-missing-vi-1600x1000.png) |
