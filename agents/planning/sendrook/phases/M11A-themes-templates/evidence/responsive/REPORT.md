# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-15.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `c9d5f84f5c6be2f3f915d901d118bf3dcfea1d147c68826274deea1b72581777`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| extensions | 1024×700 | 0 | [extensions-1024x700.png](extensions-1024x700.png) |
| extensions | 1285×810 | 0 | [extensions-1285x810.png](extensions-1285x810.png) |
| extensions | 1600×1000 | 0 | [extensions-1600x1000.png](extensions-1600x1000.png) |
| extensions-vi | 1024×700 | 0 | [extensions-vi-1024x700.png](extensions-vi-1024x700.png) |
| extensions-vi | 1285×810 | 0 | [extensions-vi-1285x810.png](extensions-vi-1285x810.png) |
| extensions-vi | 1600×1000 | 0 | [extensions-vi-1600x1000.png](extensions-vi-1600x1000.png) |
