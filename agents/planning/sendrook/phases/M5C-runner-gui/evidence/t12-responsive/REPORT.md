# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-12.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `0d05bfdd271453df79ccac4ef388c9604cccf6467e6b32a6d3b71cdd6ac85d1f`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| runner | 1024×700 | 0 | [runner-1024x700.png](runner-1024x700.png) |
| runner | 1285×810 | 0 | [runner-1285x810.png](runner-1285x810.png) |
| runner | 1600×1000 | 0 | [runner-1600x1000.png](runner-1600x1000.png) |
| runner-vi | 1024×700 | 0 | [runner-vi-1024x700.png](runner-vi-1024x700.png) |
| runner-vi | 1285×810 | 0 | [runner-vi-1285x810.png](runner-vi-1285x810.png) |
| runner-vi | 1600×1000 | 0 | [runner-vi-1600x1000.png](runner-vi-1600x1000.png) |
