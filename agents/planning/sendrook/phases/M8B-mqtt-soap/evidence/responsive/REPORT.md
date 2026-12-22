# Responsive gate

`node tools/fidelity/responsive.js`, headless Chrome at device scale factor 1, 2026-12-14.
Checks (rules in `tools/fidelity/responsive.js`, `pageChecks`): text cut without an ellipsis (`clip`),
overlapping controls (`overlap`), unintended horizontal scroll (`hscroll`).
Source hash (`compare.py --hash`, app/ui/src + locales): src_hash `ae7ce702a34a74a731e708dbc1015d664e8c2a0da3962b75f689be9f0b55722c`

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
