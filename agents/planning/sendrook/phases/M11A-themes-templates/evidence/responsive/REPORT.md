# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-15.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `63b3ab27f82125192421741ab9c7786087ce416643cbe187fc4224c31ae0d990`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| extensions | 1024×700 | 0 | [extensions-1024x700.png](extensions-1024x700.png) |
| extensions | 1285×810 | 0 | [extensions-1285x810.png](extensions-1285x810.png) |
| extensions | 1600×1000 | 0 | [extensions-1600x1000.png](extensions-1600x1000.png) |
| extensions-vi | 1024×700 | 0 | [extensions-vi-1024x700.png](extensions-vi-1024x700.png) |
| extensions-vi | 1285×810 | 0 | [extensions-vi-1285x810.png](extensions-vi-1285x810.png) |
| extensions-vi | 1600×1000 | 0 | [extensions-vi-1600x1000.png](extensions-vi-1600x1000.png) |
