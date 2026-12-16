Variant: full-24 (user chốt 2026-12-16)

# M12R-architecture — brief từ user (2026-12-16)

> **Phương án đã chốt: đầy đủ, 24 crate.** Làm đủ mọi slice S0–S7, gồm cả `sendrook-process` và `sendrook-test-support`. Crate `process` vẫn phải đi kèm clippy `disallowed-methods`, vì riêng một crate không ngăn được chỗ khác gọi `std::process::Command`. Bỏ qua các phương án "gọn" từng được bàn; chúng không phải yêu cầu.

> Nguồn: session tư vấn kiến trúc (so sánh TablePro core + HireTrust backend). User duyệt và yêu cầu chèn phase này NGAY SAU M12A, trước M12B, làm luôn trong chế độ `--all --auto`. Dùng file này làm đầu vào cho M12R-CONTEXT.md.

## Quyết định user ĐÃ DUYỆT (2026-12-16): ghi vào Key Decisions của PROJECT.md trước khi sửa ARCHITECTURE.md

1. **AR-01, thêm lớp.** Thứ tự từ trong ra:
   - L0 `model`
   - L1 thuần: template, auth, import, spec, i18n
   - L2 infra: http, storage, workspace, script, git, plugin, process
   - L3 giao thức: proto-*, grpc, mcp client
   - L4 `engine`
   - L5 tính năng: ai, mock, load, monitor+schedule+report, mcp-server
   - L6 adapter / composition root: app/src-tauri, cli, platform

   Phụ thuộc chỉ đi vào trong. Các crate L3 không phụ thuộc lẫn nhau, cũng không phụ thuộc engine hay storage.
2. **AR-03.** app và cli được phụ thuộc engine, các crate L5 chúng dùng, và `platform`. Không còn giới hạn "chỉ engine".
3. **AR-80.** Các port `SecretStore`, `HistoryStore`, `DataDirFs` nằm ở `storage`. Keychain theo từng OS và age fallback nằm ở crate `platform`. Engine không còn default secret store; app và cli tự dựng rồi truyền vào.
4. **Luật mới: composition root.** Chỉ app và cli được dựng adapter và ghép module. Service nhận dependency qua `Arc<dyn Port>`. Tính năng tuỳ chọn (AI…) dùng `Option<Arc<dyn Port>>`.
5. **Luật mới: global state.** Cấm `static` có thể thay đổi (Mutex, RwLock, Atomic, HashMap bọc trong OnceLock/LazyLock). Được dùng `LazyLock<Regex>` và các hằng chỉ đọc.
6. **Luật mới: process.** Crate `process` là nơi duy nhất được gọi `std::process::Command` / `tokio::process::Command`. Mọi chỗ khác bị cấm bằng `disallowed-methods` trong `clippy.toml`.
7. **Chuyển tài liệu kiến trúc.** Đưa `agents/planning/sendrook/ARCHITECTURE.md` ra `ARCHITECTURE.md` ở root, giữ nguyên các luật AR-xx. Thêm bảng "crate → được phép phụ thuộc" và bảng seam platform theo kiểu TablePro `core/ARCHITECTURE.md`. Sửa mọi link đang trỏ tới đường cũ.

## Bằng chứng hiện trạng (vì sao làm)

- `crates/engine` có 48.9k LOC, 59 module dính chéo nhau:
  - vòng `history ↔ monitor`;
  - phụ thuộc ngược `history → send`, `assertions → send`;
  - `session → send/history/cookies`.
- Giao thức được phân nhánh bằng `match RequestKind` rải ở `session.rs:919,1141,1571-1597,1747` và `send.rs:59-71,413-416`. Thêm một giao thức nghĩa là phải sửa cả model, session và send.
- `engine/src/fixture` (4.6k LOC, chỉ dùng cho test) nằm trong crate prod.
- `Command::new` xuất hiện ở `engine/git.rs:176,272,302`, `engine/mcp/process.rs:57`, `engine/transform.rs:622`, `git/cli.rs:99`, và trong `app/src-tauri/src/shell_path.rs`.
- Có state toàn cục thay đổi được:
  - `engine/secrets.rs:344` `STORES`, đóng vai service locator ẩn;
  - `http/tls.rs:280` `CONFIGS`;
  - `engine/undo.rs:23` `NEXT_ID`.
- `SharedOptions` (`engine/lib.rs:116`) đã cho tiêm dependency, nhưng khi nhận `None` thì engine tự dựng keychain (`secrets.rs:342 default_store`).
- Đã có sẵn và GIỮ NGUYÊN: `crates/engine/tests/layering.rs` (`allowed()` ở dòng 130, `FORBIDDEN_IN_PURE` ở dòng 192). Mỗi bước cập nhật bảng này, không viết cơ chế kiểm tra mới.

## Các slice

Mỗi slice là 1 commit và không đổi hành vi: chỉ chuyển code. Sửa logic thì tách thành commit riêng.

- **S0.** Đưa ARCHITECTURE.md ra root, ghi Key Decisions, thêm bảng luật mới.
- **S1.** Crate `sendrook-test-support` (chỉ dùng khi dev): chuyển `engine/src/fixture` sang, xoá feature `fixture` của engine.
- **S2.** Crate `sendrook-process` (không phụ thuộc crate nội bộ nào):
  - gom 5 chỗ `Command::new` vào đây;
  - gom thêm logic PATH trong `shell_path.rs` nếu hợp lý;
  - thêm `disallowed-methods`.
- **S3.** Crate `sendrook-storage` (gộp hoặc mở rộng `sendrook-store`) và crate `sendrook-platform`:
  - chuyển `secrets` (trait + FallbackStore/age), `cookies`, `data_dir`, `saved` cùng các port sang `storage`;
  - đưa KeyringStore theo OS sang `platform`;
  - bỏ `default_store` và global `STORES`; app và cli tự dựng rồi truyền vào qua `SharedOptions` (thành field bắt buộc);
  - đổi global `CONFIGS` trong `http/tls.rs` và `NEXT_ID` trong `undo` thành field của struct sở hữu.
- **S4.** Các crate L5 `sendrook-ai`, `sendrook-mock`, `sendrook-load`. Đã đo: không module nào trong engine dùng chúng. Các crate này phụ thuộc engine; app và cli phụ thuộc chúng. AI là `Option<Arc<dyn …>>`.
- **S5.** Gỡ vòng phụ thuộc bằng **bridge adapter** (theo mẫu HireTrust `jobnow/backend/internal/adapter/bridge` và `cmd/jobnow/main.go`):
  - Module cần chức năng của module khác thì khai báo trait riêng trong `ports.rs` của mình. Engine hoặc composition root implement trait đó bằng cách bọc service bên kia.
  - Áp cho `history → send`, `assertions → send`, `history ↔ monitor`.
  - Sau đó chuyển `history` vào `storage`, đưa `monitor`/`schedule`/`report` lên L5.
  - **Trước khi làm**, xác nhận từng cạnh bằng `lsp references`: số liệu ở trên đo bằng grep `crate::`, không thấy `use super::` hay re-export.
- **S6.** `Protocol` trait cùng `ProtocolCapabilities` trong `model`, theo mẫu TablePro (`DatabaseDriver`, `DriverCapabilities`, `DriverRegistry`):
  - `ProtocolRegistry` là map `RequestKind → Arc<dyn Protocol>`, đăng ký ở composition root (app/cli).
  - Làm thí điểm với MQTT thành `sendrook-proto-mqtt`, vì nó có dep riêng là rumqttc.
  - Sau đó gộp WS, SSE, Socket.IO, GraphQL-WS thành `sendrook-proto-realtime` (dùng chung tungstenite); `grpc` và `mcp` implement trait.
  - Xoá dần các `match RequestKind` trong session.rs và send.rs.
  - Chỉ tách thành crate riêng khi giao thức có dep riêng.
- **S7.** Đo lại và ghi vào RUN-REPORT: LOC của engine (ước tính sau S1–S6 ≈ 28–29k, từ 48.9k; muốn xuống 15–20k thì cần một đợt hai, tách thêm plugins/themes/import-export/spec_sync. Đợt hai KHÔNG thuộc phase này, chỉ ghi vào Backlog), số vòng phụ thuộc (phải bằng 0), số `match RequestKind` còn lại trong engine.

## Template cho mọi crate mới

Theo mẫu HireTrust `domain/<ctx>/{ports,service,errors}.go`:
- `src/ports.rs`: các trait mà crate cần từ bên ngoài.
- `src/lib.rs`: Service giữ `Arc<dyn Port>`, nhận qua `new`.
- `src/error.rs`: enum thiserror kèm `code()` ổn định (AR-62, AR-70).

## Acceptance

- **AC-1.** `ARCHITECTURE.md` ở root có bảng crate → phụ thuộc cho phép. `layering.rs::allowed()` khớp đúng bảng đó. Có test cấm L3 phụ thuộc L3.
- **AC-2.** `engine` không còn các module `fixture`, `secrets` (phần implement keychain), `cookies`, `data_dir`, `saved`, `ai`, `mock`, `load`, `history`, `monitor`, `schedule`, `report`.
- **AC-3.** `process::Command` chỉ còn xuất hiện trong `sendrook-process` (và trong test). Clippy `disallowed-methods` đã bật.
- **AC-4.** Code prod không còn static thay đổi được. Kiểm bằng test trong layering.rs.
- **AC-5.** Không còn vòng phụ thuộc giữa các module trong engine (history, monitor, send, assertions).
- **AC-6.** Thêm một giao thức chỉ cần một crate mới cộng một dòng đăng ký. Chứng minh bằng việc engine không gọi tên `proto-mqtt` trực tiếp; chỉ composition root đăng ký nó. Thêm một test kiểm tra rằng số `RequestKind::` trong `engine/src/session.rs` và `engine/src/send.rs` chỉ được giảm, không được tăng so với mức đã chốt khi kết thúc phase.
- **AC-7.** Không đổi hành vi. Sau MỖI slice chạy đủ verify-gate:
  - `cargo fmt --all --check && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace && cargo deny check licenses bans`
  - thêm `pnpm -C app/ui check && pnpm -C app/ui test` khi bindings tauri-specta đổi.

  Cuối phase chạy thêm `cargo test --release --workspace --all-features` và `pnpm -C app/ui test:acceptance && pnpm -C app/ui build`. Bindings TS sinh lại không có diff ngoài ý muốn (AR-60).

## Ràng buộc

- Không ghi mã phase hay mã AC trong comment code (luật ckit). Tên test nghiệm thu `ac_NN_*` vẫn giữ theo quyết định cũ.
- Nếu một slice làm vỡ API công khai mà UI đang dùng: dừng slice đó, ghi NEEDS-CONFIRM vào USER-REVIEW.md, rồi làm tiếp slice khác.
- S6 là slice lớn nhất. Nếu vượt khả năng của phase: ship S0–S5 cùng thí điểm MQTT, phần giao thức còn lại ghi rõ vào Backlog (không để TODO trong code).

## Rules + skill đã có (2026-12-16)
- `.omp/rules/architecture-index.md` (alwaysApply: bản đồ lớp + bảng glob → rule) và 7 rule TTSR theo tầng: `rust-pure-crates`, `rust-infra-crates`, `rust-protocol-crates`, `rust-engine`, `rust-feature-crates`, `rust-composition-root`, `rust-crate-manifest`. Skill `.omp/skills/sendrook-architecture/` gồm các recipe: thêm crate, chuyển module ra khỏi engine, bridge, thêm protocol, bỏ global state, review.
- S0: sau khi chuyển ARCHITECTURE.md ra root, bỏ câu "while it is not there yet…" trong `architecture-index.md` và `SKILL.md`.
- Mỗi slice tạo crate mới: cập nhật bảng trong `architecture-index.md`. Nếu là tầng mới thì cập nhật thêm `scope` của rule tương ứng. Sau đó chạy `omp ttsr list` để kiểm tra.

## Tham khảo

- TablePro: https://github.com/TableProApp/TablePro/blob/main/core/ARCHITECTURE.md
- HireTrust: `/Library/WebServer/Documents/source/dante/jobnow/backend`, gồm `.golangci.yml` (depguard), `cmd/jobnow/main.go`, `internal/adapter/bridge`.
