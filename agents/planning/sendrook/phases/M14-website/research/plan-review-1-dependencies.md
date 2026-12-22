# Plan-review round 1, lens: dependencies (Phụ thuộc đúng, Nghiệm thu, Skill đúng, Độ rộng)

Verdict: NEEDS-FIX (2 real cross-task races, 1 skill gap; graph otherwise sound)

## Findings

1. [P1] M14-01-PLAN L15-21 (T3..T6 `[verify:]`) + L36: SITE_DIST isolates only the OUTPUT. Every T3..T6 verify runs `pnpm -C site build` over the whole shared `site/src` (execute.md L66: agents share one working tree). A sibling's half-written `.astro` or a docs `.md` missing `title`/`description` (Starlight content schema) fails the build for all 4 tasks, so verify of T3 can fail on T5's file and a dev may "fix" a file it does not own. L36 only tells to rerun on `.astro` cache errors. Also the content-layer cache `node_modules/.astro` (data-store) is shared by concurrent builds. Fix: (a) T1 sets `cacheDir: process.env.SITE_DIST ? process.env.SITE_DIST + '-cache' : undefined` (or a sibling env var) in astro.config so builds don't share the data store; (b) L36: a build error located in a file outside the task's `[file:]` = wait for / re-verify after the owning task, never edit it; or run T3..T6 with `engine_ready {worktree:true}` (but then `site/node_modules` is absent in the worktree: L4 "only T1 installs" must allow `pnpm -C site install --frozen-lockfile --offline` in the worktree).

2. [P1] L20 (T5) vs L21 (T6): T5's `docs.test.mjs` asserts AC-06.c over EVERY `/docs/**` and `/vi/docs/**` page, which includes T6's `cli.md` (+ T1 index). T5 green therefore depends on T6's in-progress content, with no edge. Fix: scope T5's unit test of AC-06.c to T5's own 4 pages (quick-start, collection-format en/vi); the all-pages clause stays with T0/TZ (already depends on T6). Do NOT add T5->T6 (would serialize tier 2).

3. [P2] L11 (T1) `[skill: impeccable]` only, yet T1 owns the whole visual system (Base.astro, tokens.css, site.css, starlight.css; CONTEXT "Giao diện"). D13 + L35 say design tasks use impeccable + design-taste-frontend; T3/T4 have both, T1 (where the one-accent / no-webfont / motion rules are actually set) lacks it. Fix: `[skill: impeccable, design-taste-frontend]` on T1.

4. [P3] L13 (T2) `[skill: impeccable]` for a byte-copy + sha256 test: no design decision (image choice is fixed in CONTEXT "Ảnh"). Use `karpathy-guidelines` like T7/T8/T9. Harmless if kept.

5. [P3] M14-GATE.steps L35-43: `accept-ci` and `workflows-unit` lack `env -u SITE_DIST` while every other dist-reading step has it. Their AC-14.g CNAME check reads `$SITE_DIST` when set; a stale `/tmp/sendrook-site.*` from a T3..T6 verify (built before T9's CNAME existed) gives a false FAIL, or a false PASS on an old dist. Fix: prefix both with `env -u SITE_DIST`.

## Checked, OK
- T7/T8/T9/T2 `[depends: —]`: verifies are `node --test` on stdlib-only `.mjs` with temp fixtures (T7, T8 Chrome present at /Applications), `python3 unittest` + PyYAML 6.0.3 + `/opt/homebrew/bin/actionlint` (T9); none needs T1's node_modules/package.json. `.mjs` so no `"type":"module"` dependency.
- No two tasks share a file: `.gitignore`, package.json, lockfile, astro.config, Base, ui.ts -> T1 only; ci.yml/site.yml -> T9 only; `site/public/` split favicon (T1) / CNAME (T9). Only T1 installs.
- No redundant edges: T3->T2 (getImage of screens), T3..T6->T1 (Base/Starlight/ui.ts) are real. T6's `cli-commands.mjs` is not imported by T5 (T5 parses the enum itself), so no hidden edge.
- T0 `[depends: —]` + `[acceptance]`; TZ depends on T0..T9 (all code tasks) and carries AC-01..AC-14 = every must-test AC; AC-15 is verify-only/manual. Shape correct.
- Width 6·4·1 (effective 4·4·1 with max_parallel 4): tier 3 is TZ alone by construction; nothing in tier 2 can move up.
- No `assp-skill` anywhere (D13 respected).
