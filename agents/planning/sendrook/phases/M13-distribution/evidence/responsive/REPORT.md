# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-22.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `dd730bb9e58e643c4d7e292fabd6c8eb6ac21d16858699b9f3e363360c8ee023`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| update | 1024×700 | 0 | [update-1024x700.png](update-1024x700.png) |
| update | 1285×810 | 0 | [update-1285x810.png](update-1285x810.png) |
| update | 1600×1000 | 0 | [update-1600x1000.png](update-1600x1000.png) |
| update-vi | 1024×700 | 0 | [update-vi-1024x700.png](update-vi-1024x700.png) |
| update-vi | 1285×810 | 0 | [update-vi-1285x810.png](update-vi-1285x810.png) |
| update-vi | 1600×1000 | 0 | [update-vi-1600x1000.png](update-vi-1600x1000.png) |
