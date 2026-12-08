# M4 — có tách phase không, thứ tự nào? (research/split)

## Khuyến nghị: (D) tách 3 phase — **M4-import-export → M4B-history → M4C-interop**

| Phase | UC | Ước lượng | Cần |
|---|---|---|---|
| **M4-import-export** | UC16, UC17, UC66 + từ UC45: **environment/globals Postman** | ~14 AC / ~17 task | M0, M1, M3, M3B |
| **M4B-history** | UC15, UC46, UC32 (đổi vị trí thư mục dữ liệu) | ~13 AC / ~16 task | M3B, M4 |
| **M4C-interop** | UC45 phần còn lại: Bruno `.bru`, HAR (import + export), Swagger 2.0, export OpenAPI 3, import hàng loạt kéo-thả thư mục | ~11 AC / ~13 task | M4 |

Giữ 1 phase (A) ≈ 38 AC / ~45 task. Tách 2 (B/C) thì phần import-export (UC16+17+45+66) vẫn ≈ 25 AC / ~30 task, **lớn hơn M3B** (22 AC / 26 task, cần 2 vòng converge). 3 phase giữ mỗi phase ≤ ~15 AC, cỡ M3 (20 task, không cần converge nặng).

## Lý do

1. **Demo + phụ thuộc đều trỏ vào import, không vào history.** Demo "import collection Postman thật của team rồi gửi được" chỉ cần UC16 (+ env Postman). M5 cần "collection đã import", M9 cần "import OpenAPI": cả hai nằm trong M4 mới. History không là đầu vào bắt buộc của M5/M9 → làm import trước để mở đường M5 sớm nhất (loại C).
2. **Rủi ro thấp làm trước.** Import/export là code thuần trong crate đã có (`sendrook-import`: `curl::{parse, parse_request, export}`, `ImportError::{code,args}`, `Diagnostic`), test golden (AR-91/92), không IO, không dependency mới nặng. History cần **crate mới `sendrook-store`** (SQLite + FTS5, migration, retention 30 ngày/5.000 bản ghi AR-85, che secret AR-83, đổi thư mục dữ liệu UC32, sửa sơ đồ crate + test layering, kiểm `cargo deny` cho `rusqlite`/`libsqlite3-sys` bundled) → hạ tầng mới, nên là phase riêng.
3. **Env/globals Postman kéo vào M4.** Collection Postman thật hầu như luôn dùng `{{baseUrl}}` từ environment riêng; không import được env thì Demo "gửi được" không đạt. Cùng họ format v2.1, ~1 AC. Đây là tách một phần UC45 (như M1 đã tách UC32) — ghi NEEDS-CONFIRM (auto).
4. **UC66 đi cùng UC17.** Snippet chạy chung một IR (`ResolvedRequest` đã che secret → generator từng ngôn ngữ); 7 ngôn ngữ thêm chỉ là thêm dòng vào bảng golden. Tách UC66 ra thì sinh thêm AC mà không giảm rủi ro.
5. **UC45 còn lại là phần đuôi dài, giá trị thấp hơn so với "bỏ Postman".** Bruno/HAR/Swagger 2/export OpenAPI dùng lại khung importer (warning có vị trí, golden) do M4 dựng → nhanh, ít rủi ro, nên để sau cùng và có thể chạy song song với M5.
6. **Thứ tự M4B trước M4C:** history là thói quen dùng hằng ngày của người bỏ Postman (UC15 + so sánh N response UC46); M6 (UC63 "lưu lịch sử chạy") dùng lại `sendrook-store`. M4C không chặn phase nào gần.
7. M4B cần M4 chỉ ở mức nhẹ: "copy as cURL/snippet" từ một mục history dùng `export::{curl,snippet}`; "lưu vào collection" dùng thao tác workspace đã có. Nếu muốn song song: M4B chỉ cần M3B (che secret) và có thể chạy cùng lúc với M4 — khuyến nghị vẫn làm tuần tự để một người/một engine.

Phương án dự phòng nếu user không muốn 3 phase: (B) nhưng **chuyển env/globals Postman vào M4** và chấp nhận ~25 AC (dự trù 2–3 vòng converge như M3B).

## Rủi ro / bẫy khi tách
- `sendrook-import` đang chứa cả `curl::export` (xuất cURL) và `format::{pretty_json, pretty_xml}` — contract cũ viết `export::{curl,snippet}`. M4 phải chốt: module `sendrook_import::export::{curl, snippet, postman}` (giữ crate thuần, AR-02) hay crate mới `sendrook-export`. Đề xuất: giữ trong `sendrook-import` (cùng model, cùng golden), chuyển `curl::export` → `export::curl` (cutover sạch, sửa caller `export_curl` trong engine `send.rs`).
- History khác `ResponseStore` (per-tab, 2 snapshot, chỉ để hiển thị) và `ChainCache` (chaining). M4B **không** thay hai cái này; UC46 "so sánh" nên dùng lại `response_diff` với `Lease` trỏ vào bản ghi history — cần mở rộng `Lease`, không viết diff mới.
- AR-83 che secret phải áp **trước** khi ghi store (dùng lại `console_redact`/danh sách giá trị secret của M3B), không phải lúc đọc.
- UC32 đổi thư mục dữ liệu: di chuyển file SQLite đang mở + `settings.json` + cookie jar/age file — phải đóng store, copy atomic, mở lại; để ở M4B (nơi có store), không ở M4.
- Mã UC: tách UC45 giữa M4 và M4C → bảng REQUIREMENTS cột Phase ghi `M4 (env/globals Postman), M4C`.

## Dòng ROADMAP viết lại

Phases (thay dòng M4):
```
- [ ] **M4-import-export** — Import Postman v2.1 (+ environment/globals), Insomnia v4/v5, OpenAPI 3.x, cURL; export request ra cURL + snippet (reqwest, fetch, requests, net/http, HTTPie, wget, PHP, Java, C#, Swift, Kotlin); export collection sang Postman v2.1 (không kèm giá trị secret). *Demo: import collection + environment Postman thật của team rồi gửi được; copy snippet Python chạy ra cùng response.* · cần: M0,M1,M3,M3B · UC: UC16, UC17, UC66, UC45 (chỉ env/globals Postman)
- [ ] **M4B-history** — Crate `sendrook-store` (SQLite): history mọi request đã gửi (che secret, body ≤ 1 MB, 30 ngày/5.000 bản ghi cấu hình được), tìm kiếm toàn văn, mở lại, lưu vào collection; N response gần nhất mỗi request + so sánh; đổi vị trí thư mục dữ liệu. *Demo: tìm "token" trong history cả workspace, mở lại request hôm qua, so sánh 2 response.* · cần: M3B,M4 · UC: UC15, UC46, UC32 (đổi thư mục dữ liệu)
- [ ] **M4C-interop** — Import Bruno `.bru`, HAR, Swagger 2.0; export HAR + OpenAPI 3 từ collection; import hàng loạt bằng kéo-thả thư mục. *Demo: kéo thư mục chứa .bru + HAR + swagger.json vào app → ra 3 collection, mọi mục bỏ qua có warning.* · cần: M4 · UC: UC45 (trừ env/globals Postman)
```
Sửa dòng phụ thuộc khác: M5 `cần: M3,M4` (giữ); M6 `cần: M5,M4B` (UC63 lưu lịch sử chạy dùng store); M9 `cần: M4 (import OpenAPI), M4C (export OpenAPI 3), M2 (example)`.

Dependency graph:
```
M0 → M1 → M1B ─┬─→ M3 → M3B ─┬─→ M4 ─┬─→ M5 ─┬─→ M6 (cần M4B)
               │       │     │       ├─→ M4B ─┘
               │       │     │       └─→ M4C ─→ M9 ←─ M2 (example)
               │       │     │               (M11 cần M3B, M5)
               │       └─→ M7 ─┬─→ M8
               │               └─→ M12 (cần M5, M7)
               ├─→ M2   (song song với M3)
               └─→ M10  (song song bất kỳ lúc nào)
mọi phase ─────────────────→ M13 (cuối)
```
Ghi chú thêm: "M4B và M4C độc lập nhau, cả hai chạy song song được với M5 sau M4."

Integration Contracts (thay dòng "M4 export" và "M4/M2 → M9"):
```
- **M4 export:** crate thuần `sendrook_import::{postman::{parse, parse_environment}, insomnia::parse, openapi::parse, curl::parse} -> Result<(Collection | Vec<Environment>, Vec<Diagnostic>), ImportError>` (AR-91: mục bỏ qua = Diagnostic có vị trí); `sendrook_import::export::{curl, snippet(Lang, &ResolvedRequest), postman(&Collection, ExportOptions)}` (che secret AR-83; `curl::export` cũ dời vào `export::curl`); engine `import_file`/`export_*` + Tauri `import_*`/`export_*` → M4B (copy từ history), M4C (khung importer), M5 (runner dùng collection đã import), M9 (OpenAPI import).
- **M4B export:** crate `sendrook_store::{Store::open(dir), History::{record, search, get, list_for_request, prune}}` (SQLite + FTS5, chỉ engine phụ thuộc, AR-03), `HistoryEntry {id: Ulid, request_id, sent: SentRequest (đã che), response_head, body ≤ 1 MB, truncated}`; settings `history.{max_days, max_records}` + `data_dir` → M6 (lịch sử chạy theo lịch), M12.
- **M4C export:** `sendrook_import::{bruno, har, swagger2}::parse`, `sendrook_import::export::{har, openapi}` + import hàng loạt `import_dir` → M9.
- **M4/M4C/M2 → M9:** importer OpenAPI (M4) + export OpenAPI 3 (M4C) + example cạnh request (M2) → mock server khớp route, đồng bộ spec ⇄ collection.
```

PROJECT.md Key Decisions (append, Ai quyết = auto): `M4 | Tách M4 thành M4-import-export (UC16, UC17, UC66, env/globals Postman của UC45) → M4B-history (UC15, UC46, UC32 đổi thư mục dữ liệu, crate mới sendrook-store) → M4C-interop (phần còn lại UC45); M6 cần thêm M4B, M9 cần thêm M4C | ~38 AC quá lớn cho 1 phase (M3B 22 AC đã cần 2 vòng converge); Demo + M5/M9 chỉ cần import; store là hạ tầng mới tách riêng | auto`.

## Bổ sung bản đồ
- Điểm vào import/export hiện có: `sendrook_import::curl::{parse, parse_request, export}` ← engine `send.rs` (`import_curl`, `export_curl` qua `preview` → `interpolate`). Thêm format mới: `crates/import/src/<fmt>.rs` → `lib.rs` (`ImportError` + `code()`/`args()`) → engine lệnh import → Tauri command + capability `allow-*` → `bindings.ts` → UI dialog chỉ hiển thị Diagnostic (AR-04).
- Response trong engine: `ResponseStore` (tab, current/previous) ≠ `ChainCache` (chaining) ≠ history (M4B, persistent). Diff: `transform.rs::response_diff` + `Lease`.
- Bẫy: xuất cURL/snippet phải đi qua `interpolate` (một đường resolve) rồi mới che secret; không resolve template ở nơi khác.
