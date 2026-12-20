# Build measure: engine test binaries before and after the merge

Command (both sides): `cargo test -p sendrook-engine --features acceptance --no-run -j 6`, preceded by `cargo clean -p sendrook-engine`, deps already built, `CARGO_BUILD_JOBS=4`, shared `target/` + `target/build-dir`. Run by `m12t.py measure --runs 2`; no other cargo job running.

| side | tree | run | real (s) | peak RSS (MB) | loadavg | swap used (MB) | free RAM (MB) |
|---|---|---|---|---|---|---|---|
| before | `11111496` (80 engine binaries) | 1 | 67.92 | 5344.4 | 11.05 | 9417.9 | 3338.6 |
| before | | 2 | 51.61 | 5709.5 | 12.53 | 9393.9 | 3644.2 |
| after | `3cb8ab9e` (5 engine binaries) | 1 | 27.12 | 4606.5 | 7.35 | 7947.5 | 2469.2 |
| after | | 2 | 26.05 | 3770.4 | 6.61 | 7947.5 | 2733.0 |

Both `tree_sha` values carry `-dirty` only because planning files (`agents/planning/**`) were being edited; Rust sources and manifests were clean.

| metric | before (min) | after (min) | change |
|---|---|---|---|
| real time | 51.61 s | 26.05 s | −49.5 % |
| peak RSS | 5344.4 MB | 3770.4 MB | −29.5 % |

`m12t.py measure-compare evidence/measure-before.json evidence/measure-after.json` → exit 0.

Caveat: the machine was under load on both sides (16 GB, 8–9 GB swap in use, loadavg 6–12). The before side ran under somewhat heavier load, so part of the time gain may come from that; the gap (2×) is well above the run-to-run spread on either side.
