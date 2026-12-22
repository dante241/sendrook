# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-20.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `fa2e83ba894ae0d45924417d3a45da8be412eb24a15eb83915d6cd2f04a93e6b`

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
