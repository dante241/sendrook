# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-15.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `bf424f23d1b12f0b7930372afdd0429d10efbb4ed05efc34766db5125b3183b9`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| apidesign | 1024×700 | 0 | [apidesign-1024x700.png](apidesign-1024x700.png) |
| apidesign | 1285×810 | 0 | [apidesign-1285x810.png](apidesign-1285x810.png) |
| apidesign | 1600×1000 | 0 | [apidesign-1600x1000.png](apidesign-1600x1000.png) |
| apidesign-vi | 1024×700 | 0 | [apidesign-vi-1024x700.png](apidesign-vi-1024x700.png) |
| apidesign-vi | 1285×810 | 0 | [apidesign-vi-1285x810.png](apidesign-vi-1285x810.png) |
| apidesign-vi | 1600×1000 | 0 | [apidesign-vi-1600x1000.png](apidesign-vi-1600x1000.png) |
| apidesign-docs | 1024×700 | 0 | [apidesign-docs-1024x700.png](apidesign-docs-1024x700.png) |
| apidesign-docs | 1285×810 | 0 | [apidesign-docs-1285x810.png](apidesign-docs-1285x810.png) |
| apidesign-docs | 1600×1000 | 0 | [apidesign-docs-1600x1000.png](apidesign-docs-1600x1000.png) |
| apidesign-mock | 1024×700 | 0 | [apidesign-mock-1024x700.png](apidesign-mock-1024x700.png) |
| apidesign-mock | 1285×810 | 0 | [apidesign-mock-1285x810.png](apidesign-mock-1285x810.png) |
| apidesign-mock | 1600×1000 | 0 | [apidesign-mock-1600x1000.png](apidesign-mock-1600x1000.png) |
| apidesign-mock-vi | 1024×700 | 0 | [apidesign-mock-vi-1024x700.png](apidesign-mock-vi-1024x700.png) |
| apidesign-mock-vi | 1285×810 | 0 | [apidesign-mock-vi-1285x810.png](apidesign-mock-vi-1285x810.png) |
| apidesign-mock-vi | 1600×1000 | 0 | [apidesign-mock-vi-1600x1000.png](apidesign-mock-vi-1600x1000.png) |
