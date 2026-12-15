# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-15.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `e471a41245c703eb12872025f5b63a443c766b55f32f72d8ad49d4c78a7594ca`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| git | 1024×700 | 0 | [git-1024x700.png](git-1024x700.png) |
| git | 1285×810 | 0 | [git-1285x810.png](git-1285x810.png) |
| git | 1600×1000 | 0 | [git-1600x1000.png](git-1600x1000.png) |
| git-vi | 1024×700 | 0 | [git-vi-1024x700.png](git-vi-1024x700.png) |
| git-vi | 1285×810 | 0 | [git-vi-1285x810.png](git-vi-1285x810.png) |
| git-vi | 1600×1000 | 0 | [git-vi-1600x1000.png](git-vi-1600x1000.png) |
| git-diff | 1024×700 | 0 | [git-diff-1024x700.png](git-diff-1024x700.png) |
| git-diff | 1285×810 | 0 | [git-diff-1285x810.png](git-diff-1285x810.png) |
| git-diff | 1600×1000 | 0 | [git-diff-1600x1000.png](git-diff-1600x1000.png) |
