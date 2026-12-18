# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-18.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `14a0e1ffedc2f3a7afe0d888b97eaf0679f436a1f4516fc4f94124deb08f83e3`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| assistant-agent | 1024×700 | 0 | [assistant-agent-1024x700.png](assistant-agent-1024x700.png) |
| assistant-agent | 1285×810 | 0 | [assistant-agent-1285x810.png](assistant-agent-1285x810.png) |
| assistant-agent | 1600×1000 | 0 | [assistant-agent-1600x1000.png](assistant-agent-1600x1000.png) |
| assistant-agent-vi | 1024×700 | 0 | [assistant-agent-vi-1024x700.png](assistant-agent-vi-1024x700.png) |
| assistant-agent-vi | 1285×810 | 0 | [assistant-agent-vi-1285x810.png](assistant-agent-vi-1285x810.png) |
| assistant-agent-vi | 1600×1000 | 0 | [assistant-agent-vi-1600x1000.png](assistant-agent-vi-1600x1000.png) |
| assistant-agent-review | 1024×700 | 0 | [assistant-agent-review-1024x700.png](assistant-agent-review-1024x700.png) |
| assistant-agent-review | 1285×810 | 0 | [assistant-agent-review-1285x810.png](assistant-agent-review-1285x810.png) |
| assistant-agent-review | 1600×1000 | 0 | [assistant-agent-review-1600x1000.png](assistant-agent-review-1600x1000.png) |
| assistant-agent-review-vi | 1024×700 | 0 | [assistant-agent-review-vi-1024x700.png](assistant-agent-review-vi-1024x700.png) |
| assistant-agent-review-vi | 1285×810 | 0 | [assistant-agent-review-vi-1285x810.png](assistant-agent-review-vi-1285x810.png) |
| assistant-agent-review-vi | 1600×1000 | 0 | [assistant-agent-review-vi-1600x1000.png](assistant-agent-review-vi-1600x1000.png) |
