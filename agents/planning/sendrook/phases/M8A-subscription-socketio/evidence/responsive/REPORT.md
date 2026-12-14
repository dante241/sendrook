# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-14.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `90c501b74cebd75837882b9139a56e5556cecbae5e0d1f250335a3ed4c145b30`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| realtime-sio | 1024×700 | 0 | [realtime-sio-1024x700.png](realtime-sio-1024x700.png) |
| realtime-sio | 1285×810 | 0 | [realtime-sio-1285x810.png](realtime-sio-1285x810.png) |
| realtime-sio | 1600×1000 | 0 | [realtime-sio-1600x1000.png](realtime-sio-1600x1000.png) |
| realtime-sio-vi | 1024×700 | 0 | [realtime-sio-vi-1024x700.png](realtime-sio-vi-1024x700.png) |
| realtime-sio-vi | 1285×810 | 0 | [realtime-sio-vi-1285x810.png](realtime-sio-vi-1285x810.png) |
| realtime-sio-vi | 1600×1000 | 0 | [realtime-sio-vi-1600x1000.png](realtime-sio-vi-1600x1000.png) |
| graphql-subscribe | 1024×700 | 0 | [graphql-subscribe-1024x700.png](graphql-subscribe-1024x700.png) |
| graphql-subscribe | 1285×810 | 0 | [graphql-subscribe-1285x810.png](graphql-subscribe-1285x810.png) |
| graphql-subscribe | 1600×1000 | 0 | [graphql-subscribe-1600x1000.png](graphql-subscribe-1600x1000.png) |
| graphql-subscribe-vi | 1024×700 | 0 | [graphql-subscribe-vi-1024x700.png](graphql-subscribe-vi-1024x700.png) |
| graphql-subscribe-vi | 1285×810 | 0 | [graphql-subscribe-vi-1285x810.png](graphql-subscribe-vi-1285x810.png) |
| graphql-subscribe-vi | 1600×1000 | 0 | [graphql-subscribe-vi-1600x1000.png](graphql-subscribe-vi-1600x1000.png) |
