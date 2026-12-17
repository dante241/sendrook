# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-17.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `a22b36f6f44d8b995b0692f52447d3380621bb7e3454696fa707547e7fa77440`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| assistant | 1024×700 | 0 | [assistant-1024x700.png](assistant-1024x700.png) |
| assistant | 1285×810 | 0 | [assistant-1285x810.png](assistant-1285x810.png) |
| assistant | 1600×1000 | 0 | [assistant-1600x1000.png](assistant-1600x1000.png) |
| assistant-vi | 1024×700 | 0 | [assistant-vi-1024x700.png](assistant-vi-1024x700.png) |
| assistant-vi | 1285×810 | 0 | [assistant-vi-1285x810.png](assistant-vi-1285x810.png) |
| assistant-vi | 1600×1000 | 0 | [assistant-vi-1600x1000.png](assistant-vi-1600x1000.png) |
| assistant-off | 1024×700 | 0 | [assistant-off-1024x700.png](assistant-off-1024x700.png) |
| assistant-off | 1285×810 | 0 | [assistant-off-1285x810.png](assistant-off-1285x810.png) |
| assistant-off | 1600×1000 | 0 | [assistant-off-1600x1000.png](assistant-off-1600x1000.png) |
| assistant-off-vi | 1024×700 | 0 | [assistant-off-vi-1024x700.png](assistant-off-vi-1024x700.png) |
| assistant-off-vi | 1285×810 | 0 | [assistant-off-vi-1285x810.png](assistant-off-vi-1285x810.png) |
| assistant-off-vi | 1600×1000 | 0 | [assistant-off-vi-1600x1000.png](assistant-off-vi-1600x1000.png) |
| settings-assistant | 1024×700 | 0 | [settings-assistant-1024x700.png](settings-assistant-1024x700.png) |
| settings-assistant | 1285×810 | 0 | [settings-assistant-1285x810.png](settings-assistant-1285x810.png) |
| settings-assistant | 1600×1000 | 0 | [settings-assistant-1600x1000.png](settings-assistant-1600x1000.png) |
| settings-assistant-vi | 1024×700 | 0 | [settings-assistant-vi-1024x700.png](settings-assistant-vi-1024x700.png) |
| settings-assistant-vi | 1285×810 | 0 | [settings-assistant-vi-1285x810.png](settings-assistant-vi-1285x810.png) |
| settings-assistant-vi | 1600×1000 | 0 | [settings-assistant-vi-1600x1000.png](settings-assistant-vi-1600x1000.png) |
