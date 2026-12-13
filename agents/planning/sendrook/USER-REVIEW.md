# Waiting for your review — Sendrook

Things the run could not decide on its own, even after asking a stronger agent. The run kept going; each item says what is waiting on it.

## M7A — 2026-12-14

### runner-light / runner-dark miss the 98 % fidelity gate on text anti-aliasing only
- Scores: runner-light 98.08 % pixels / SSIM 0.946, runner-dark 98.12 % / 0.942. The gate is ≥ 98 % and SSIM ≥ 0.95 (M4R D45, your decision).
- Cause: after your flush-sidebar commit (c051fd7d), the mockup references are rendered with the sidebar flush too (M7A-D67). The runner's 300 px setup sidebar edge now falls on a half pixel in the reference, so its text anti-aliases differently. No layout difference.
- Options: (a) accept a per-pair exception to D45 for these two pairs; (b) change the runner setup sidebar width so it lands on a whole pixel. That departs from the mockup's 300 px.
- Meanwhile: M7A ships conditionally, with these two pairs listed as NEEDS-CONFIRM in `phases/M7A-graphql-realtime/M7A-VERIFICATION.md`.
