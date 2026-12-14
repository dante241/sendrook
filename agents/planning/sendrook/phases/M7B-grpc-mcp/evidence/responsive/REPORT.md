# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-14.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `1d263bf7061fcafc88dcb820bd86379a18b085a8f951d380b97862d70eb41fbf`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| grpc | 1024×700 | 0 | [grpc-1024x700.png](grpc-1024x700.png) |
| grpc | 1285×810 | 0 | [grpc-1285x810.png](grpc-1285x810.png) |
| grpc | 1600×1000 | 0 | [grpc-1600x1000.png](grpc-1600x1000.png) |
| grpc-vi | 1024×700 | 0 | [grpc-vi-1024x700.png](grpc-vi-1024x700.png) |
| grpc-vi | 1285×810 | 0 | [grpc-vi-1285x810.png](grpc-vi-1285x810.png) |
| grpc-vi | 1600×1000 | 0 | [grpc-vi-1600x1000.png](grpc-vi-1600x1000.png) |
| mcp | 1024×700 | 0 | [mcp-1024x700.png](mcp-1024x700.png) |
| mcp | 1285×810 | 0 | [mcp-1285x810.png](mcp-1285x810.png) |
| mcp | 1600×1000 | 0 | [mcp-1600x1000.png](mcp-1600x1000.png) |
| mcp-vi | 1024×700 | 0 | [mcp-vi-1024x700.png](mcp-vi-1024x700.png) |
| mcp-vi | 1285×810 | 0 | [mcp-vi-1285x810.png](mcp-vi-1285x810.png) |
| mcp-vi | 1600×1000 | 0 | [mcp-vi-1600x1000.png](mcp-vi-1600x1000.png) |
