# M12T-VERIFICATION — test-binaries (self-check after go)

> Nghiệm thu phase M12T bám AC (M12T-CONTEXT.md, Goal + AC-01…AC-08). Không UC (kỹ thuật), không đặc tả ngoài.
> Phạm vi code: `fd00da1f..254dc0e0` (go T0–T12). Bản này là self-check cuối `go --auto`; `/feature ship` review + converge rồi chốt.
> Cổng: `gate_run.py M12T-GATE.steps` chạy 2026-12-20 → 37/42 bước xanh, 5 đỏ. Log: `.cache/ckit/gate/M12T-GATE/`.

## Môi trường của lần chạy này (gốc của mọi bước đỏ)

Process `omp` chạy `ckit feature run` không tới được dịch vụ launchd: build log có `Failed to start fs event stream` (FSEvents), TLS qua rustls-platform-verifier trả `OSStatus -26276` (trustd), `DARWIN_USER_CACHE_DIR … Input/output error`. Test cần theo dõi file, CA riêng, thông báo OS… fail.

- 207 test fail ở cổng (`evidence/env-fail-gate.txt`). Mọi tên đều thuộc tập đã chứng minh fail ở binary CŨ trước khi gộp: engine 84 + 66 (`evidence/env-fail-engine*.txt`, chạy `--exact` trên binary cũ: 0/150 qua), app/http/cli/workspace (dev chạy binary cũ, cùng lỗi). Không test nào ngoài tập đó fail.
- Cổng M12B/M12C (2026-12-19) xanh với chính các test này trên máy này ở phiên thường → lỗi thuộc phiên, không thuộc code.

## UC/AC verdicts

| AC | Verdict | Bằng chứng |
|---|---|---|
| AC-01 bố cục 24 binary, `autotests = false`, acceptance cần feature, guard | PASS | bước `binaries` (engine 5, tổng 24), `guard` (7 test `test_binaries::`), `acceptance-needs-feature`, `guard-arch` |
| AC-02 cùng tập test trước/sau | PASS | `list-default`, `list-all` (= trước + đúng 7 test guard mới; bước kiểm đúng 7), `compare-edge`, `ignore-count` |
| AC-03 cô lập process | NEEDS-CONFIRM | xanh: `serial-repeat-engine`, `serial-repeat-http`, `isolation-sites`, `cli-port-lock`, `self-exec-one`, `self-exec-runner-git-init`, `self-exec-app-ipc`, `app-acceptance-link`, `no-threads-1`. Đỏ do môi trường: `self-exec-app-rpc-live` (`rpc_live::ac19_f_*`), `self-exec-app-m7b-ipc` (`m7b::ipc::ac19_f_*`) — test con chạy đúng 1 test nhưng chính test đó cần launchd |
| AC-04 fixture, probe, cargo lồng qua filter mới | NEEDS-CONFIRM | xanh: `sample-filters-*` (m12c, bindings, auth purity, i18n parity, transform worker), `nested-cargo-*` (4). Đỏ do môi trường: `sample-filters-engine-m1` (`m1::engine::ac15_a/ac15_f` — watcher) |
| AC-05 cổng workspace | NEEDS-CONFIRM | xanh: `fmt`, `clippy-all`, `test-i18n`, `deny`. Đỏ do môi trường: `test-workspace`, `test-release-all-features` (chỉ 207 test trong `evidence/env-fail-gate.txt`) |
| AC-06 tham chiếu `--test` + rule + bản đồ | PASS | `refs` (351 lệnh), `refs-edge`, `rule-text`, `guard-arch` |
| AC-07 đo nhanh hơn + RAM thấp hơn | PASS | `measure-compare`: real 51.61 → 26.05 s (−49.5 %), đỉnh RSS 5344 → 3770 MB (−29.5 %); `evidence/MEASURE.md` |
| AC-08 không đổi code sản phẩm | PASS | `product-unchanged`, `manifest-diff`, `no-test-file-moved` |

## NEEDS-CONFIRM

- M12T AC-03, AC-04, AC-05: chạy lại cổng từ một phiên Terminal thường (launchd tới được), máy rảnh: `python3 ~/.omp/skills/feature/scripts/gate_run.py agents/planning/sendrook/phases/M12T-test-binaries/M12T-GATE.steps --failed`. Kỳ vọng 42/42. Ai: user (hoặc lượt `ckit feature run` kế từ phiên mới).

## Ghi chú go

- Task T2–T9, T12 chạy qua split `T<n>b` (engine doom-loop guard): verify task skip đúng tên test môi trường; T12 compare bỏ đúng 7 dòng guard mới (cùng luật ở bước gate `list-*`). Chẩn đoán ghi ở `agents/KNOWLEDGE.md` (`failure:`).
- Quyết định nhỏ của dev, ship soát: `#[expect(clippy::await_holding_lock)]` đặt ở dòng `mod` của `serial/main.rs` thay vì từng test (D7); guard đọc `Cargo.toml` bằng parser dòng tự viết (engine không có dev-dep `toml`); helper `acceptance_m4/helpers.rs` (import) nạp ở gốc acceptance; T10 sửa 3 dòng comment `--test` trong file test app/engine đã xong (orchestrator cho phép).
