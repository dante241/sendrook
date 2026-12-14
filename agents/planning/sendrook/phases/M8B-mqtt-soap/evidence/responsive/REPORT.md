# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-14.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `bf3cd6d0cc82797728274b3d1e74a6a04ce07e40c179f1840d1116032f70088b`

**PASS**

| screen | size | findings | capture |
|---|---|---|---|
| realtime-mqtt | 1024×700 | 0 | [realtime-mqtt-1024x700.png](realtime-mqtt-1024x700.png) |
| realtime-mqtt | 1285×810 | 0 | [realtime-mqtt-1285x810.png](realtime-mqtt-1285x810.png) |
| realtime-mqtt | 1600×1000 | 0 | [realtime-mqtt-1600x1000.png](realtime-mqtt-1600x1000.png) |
| realtime-mqtt-vi | 1024×700 | 0 | [realtime-mqtt-vi-1024x700.png](realtime-mqtt-vi-1024x700.png) |
| realtime-mqtt-vi | 1285×810 | 0 | [realtime-mqtt-vi-1285x810.png](realtime-mqtt-vi-1285x810.png) |
| realtime-mqtt-vi | 1600×1000 | 0 | [realtime-mqtt-vi-1600x1000.png](realtime-mqtt-vi-1600x1000.png) |
| soap | 1024×700 | 0 | [soap-1024x700.png](soap-1024x700.png) |
| soap | 1285×810 | 0 | [soap-1285x810.png](soap-1285x810.png) |
| soap | 1600×1000 | 0 | [soap-1600x1000.png](soap-1600x1000.png) |
| soap-vi | 1024×700 | 0 | [soap-vi-1024x700.png](soap-vi-1024x700.png) |
| soap-vi | 1285×810 | 0 | [soap-vi-1285x810.png](soap-vi-1285x810.png) |
| soap-vi | 1600×1000 | 0 | [soap-vi-1600x1000.png](soap-vi-1600x1000.png) |
