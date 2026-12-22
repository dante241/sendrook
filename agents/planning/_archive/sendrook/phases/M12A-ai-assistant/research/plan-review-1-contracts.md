# Plan-review vòng 1 — lens `contracts` (Hợp đồng + Mệnh đề + luật)

Phạm vi: M12A-CONTEXT (Fixture chung/GUI, Mệnh đề, Hợp đồng chung, Luật trích) + M12A-01-PLAN dòng `Hợp đồng:` + `[file:]` của task red/UI.
Đối chiếu code HEAD bằng `codegraph query|node` (secret_key, MemoryStore, SendContext, HistoryQuery, RequestEdit, AssertTarget, Scripts, ErrorInfo, SharedOptions) rồi đọc file đã định vị.

**Verdict: NEEDS-FIX** (5 × P1, 6 × P2, 1 × P3).

## Đạt
- **Luật trích:** mọi mã ở cột Nguồn (AR-01/02/03/04/05/12/13/34/40/60/61/62/71/72/80/82/83/84/101/120–123/126/131, M4R D45/D46/D62/D67) có dòng; so script với `ARCHITECTURE.md`: 26/26 dòng AR khớp nguyên văn từng ký tự. M4R D62/D67 khớp `M4R-CONTEXT.md`.
- **`[manual]`:** chỉ AC-29.d (vibrancy/bóng native, headless Chrome không thấy) và AC-31.b (provider/credential thật), cả hai thuộc nhóm script không quan sát được. Hợp lệ.
- **Thị giác:** có AC-29 khớp mockup đo bằng `compare.py` (D45, bốn vùng, GATE `fidelity`/`assistant-pairs`/`d67-masks`/`no-m12-phase-masks`), AC-30 responsive 18 hàng; T12 chỉ chụp màn fixture trong browser, không có task chụp cửa sổ native. Settings › Assistant không có artboard nên chỉ responsive. Đúng.
- **› Mã:** mọi mã mà mệnh đề dùng (`ai.*` 21 mã, `engine.no_workspace`, `script.*`, `http.*`) có trong › Mã kèm câu en + args.

## Findings

### F1 (P1) Tên khoá JSON của `AiAsk` mâu thuẫn giữa Hợp đồng và mệnh đề UI
CONTEXT dòng 242: `pub struct AiAsk { pub request_id, pub snapshot_id, pub include_body, pub include_error, … }` không có `rename_all`. Model đang dùng snake_case trên dây (`SendContext` ở `crates/model/src/vars.rs:111` không rename; `bindings.ts` `HistoryQuery_Deserialize { request_id }`), và Tauri chỉ đổi camelCase cho tham số cấp đầu. Trong khi đó AC-24.a (dòng 182, bảng dòng 65) đòi `ai_prepare({ask:{requestId, snapshotId, includeBody:true, includeError:false, …}})` và AC-22.d (dòng 177) đòi `includeError: true`. T0b sẽ viết theo camelCase còn T1/T7 sinh `bindings.ts` snake_case, nên AC-22.d/AC-24.a đỏ ở TZ.
Sửa: viết các mệnh đề AC-22.d/AC-24.a với khoá trong là `{ask:{request_id, snapshot_id, include_body, include_error, question, locale}}` (giữ quy ước của model). Không thêm camelCase vào riêng một struct.

### F2 (P1) Hợp đồng › Engine — ai thiếu Gateway và các mã của D34, lệch AC-03/D36/D38
- `ai_prepare` (dòng 253) có thứ tự `disabled → model_missing → question_empty → endpoint_invalid → endpoint_insecure` nhưng không có `endpoint_missing` (AC-03.c) và `header_invalid` (AC-03.e; D36 nói kiểm ở `ai_prepare`).
- `endpoint_insecure` chỉ ghi Anthropic/OpenAI, còn AC-03.d gồm cả gateway.
- `ai_send` (dòng 254) chỉ đọc key cho "Anthropic/OpenAI". Theo D38 (`needs_key`) thì gateway cũng cần key, vậy gateway chưa có key sẽ không ra `ai.key_missing` mà gửi đi không có auth.

T4 viết `ai_prepare` theo dòng này, T5 red test AC-03.c–e/AC-04.d theo mệnh đề, và reviewer `engine_red` chỉ thấy Hợp đồng.
Sửa: ghi thứ tự đầy đủ `disabled → model_missing → question_empty → endpoint_missing → endpoint_invalid → endpoint_insecure (needs_key(): gateway/anthropic/openai) → header_invalid`, và đổi điều kiện đọc key thành "khi `provider.needs_key()`". Câu "kiểm như `ai_prepare`" của `ai_test_connection` (dòng 257) cũng theo thứ tự này.

### F3 (P1) Fixture chung thiếu route/server mà mệnh đề cần, trong khi `ai_support.rs` bị đóng băng ở T1
Server S (dòng 34) chỉ có `POST /post` và `GET /uuid`. Các mệnh đề sau cần thêm:
- AC-10.b/c/d: response JSON 40 960 B, 1 KiB và PNG 2 000 B.
- AC-12.a: proxy ghi request T.
- AC-12.c: đích redirect R.
- AC-11.a/AC-13.d/AC-33.d/AC-34.d: một "cổng đóng".

D22 và PLAN dòng 7 giao `ai_support.rs` cho T1 và đóng băng ở đó, nên T4 (`ai_context.rs`) và T5 (`ai_send.rs`) không thêm được route. T0a dựng S riêng thì hai bản lệch nhau.
Sửa: liệt kê đủ trong Fixture chung, ví dụ `GET /big` → 200 `application/json` 40 960 B (có `team@example.com`), `GET /small` → 1 024 B JSON, `GET /png` → 200 `image/png` 2 000 B bắt đầu `\x89PNG`; T/R = `FakeProvider` thứ hai (hoặc `Recorder::start() -> (url, hits())`); `closed_port() -> u16`; cookie gieo bằng `Engine::cookie_set` (đã có, `cookies.rs:293`).

### F4 (P1) Mệnh đề cần `ai_send` nhưng giao cho task chạy trước khi `ai_send` có thật
- AC-04.d (dòng 98) "`ai_send` → `ai.key_missing`" nằm trong T1 `ai_keys.rs` (T1 `[AC: AC-04]`). Ở T1, `ai_prepare`/`ai_send` vẫn là `todo!()` (T4/T5 mới viết), nên verify của T1 panic, hoặc bỏ vế này thì `engine_red` báo INCOMPLETE.
- AC-09.a (dòng 118) gộp `context_text` (T4) với "body P nhận" (cần gửi). AC-09.e (dòng 122, `sk-ant-1` chỉ ở header) và AC-19.a (dòng 163, "lần 1 nhận Hello") cũng cần `ai_send`, nhưng thuộc T4 `ai_context.rs` (`[depends: T1, T2]`). AC-09.e không có task runner nào nhận.
- AC-01.c (dòng 82) có vế `secret_key(...)` là hàm của engine, test model `crates/model/src/ai/tests.rs` không gọi được.

Sửa: tách AC-04.d thành phần `ai_key_state` (T1) và phần `ai_send` → `key_missing` (T5 `ai_send.rs`). Tách AC-09.a thành context (T4) và body P (T5). Chuyển AC-09.e và AC-19.a sang T5 `ai_send.rs`. Ghi rõ vế `secret_key` của AC-01.c test ở `ai_keys.rs`.

### F5 (P1) Pin danh sách lệnh/menu cũ không có chủ, và vế menu của AC-22.b không có file test
Thêm `toggle-assistant` + View › Assistant làm vỡ các pin chính xác sau:
- `app/ui/src/lib/commands.test.ts:329,335` (`EXPECTED_IDS` toEqual).
- `app/ui/tests/acceptance/m2/palette.test.ts` (`planned` toEqual `COMMAND_IDS`).
- `app/ui/src/lib/components/shortcuts/CheatSheet.svelte` `GROUPS … satisfies Record<Group, …>`: lệnh mới chưa xếp nhóm là lỗi type, nên `pnpm -C app/ui check`, lệnh ĐẦU của verify T8, đỏ chắc chắn.
- `app/src-tauri/tests/menu.rs` (`COMMAND_IDS` + bố cục View `vec![...]` dòng ~329).

Không file nào nằm trong `[file:]` của T8, cũng không có ở mục "Pin phase cũ" của PLAN. Vế `menu.rs` View `Command("toggle-assistant","menu-view-assistant")` của AC-22.b (dòng 175) không có test ở task nào; chỗ hợp lý là `app/src-tauri/tests/menu.rs`.
Sửa: thêm 4 file vào `[file:]` T8 + mục pin, thêm `cargo test -p sendrook-app --test menu` vào verify T8, ghi trong Hợp đồng › UI rằng `toggle-assistant` thuộc nhóm `view` của CheatSheet.

### F6 (P2) Chữ ký API của fixture chưa đủ cho T0a (viết song song, không nhìn code)
- `FakeProvider::start`/`start_tls` là sync hay `async`, trả về gì; `requests()` sync hay async (dòng 33).
- `NdjsonSplitter` khởi tạo bằng `new()` hay `Default`, và có cần flush dòng cuối không có `\n` không (dòng 259).
- AC-33.d (dòng 220) cần "body không phải JSON" cho `/v1/models`, nhưng `FakeScript` chỉ có `models` + `models_status`. Cần thêm `models_body: Option<String>`.
- "3 hàng mockup" (AC-17.a dòng 153, AC-26, AC-31) chưa có chữ fence. Kiểu M5C `Assertion` (`target` tag `kind` snake_case: `status`/`json_path{path}`…, `op` `eq|contains|matches`, `expected: String`) không được trích vào Hợp đồng, và chưa rõ `contains` nhận `admin` hay `"admin"` để `passed true`. Ba red test (T3, T6, T0a) sẽ tự đặt mỗi bên một kiểu.

Sửa: ghi chữ ký fixture, thêm `models_body`, chép nguyên văn fence 3 hàng + trích serde `Assertion`/`AssertTarget`/`AssertOp`/`TestResult`.

### F7 (P2) AC-20.b: chưa có cách bắt log `tracing`, dễ va chạm với subscriber global đã có
`Cargo.lock` không có `tracing-subscriber` (GATE `lock-unchanged` cấm thêm). Binary `runner` đã cài subscriber global `Capture` bằng `set_global_default(Capture).unwrap()` (`crates/engine/tests/runner/plugins_host.rs:295`). Nếu `ai_send.rs` cũng cài global thì test chạy sau sẽ panic khi `test-workspace` chạy cả binary; nếu dùng `let _ =` thì bỏ sót log.
Sửa: Fixture chung định nghĩa helper, ví dụ `ai_support::trace_capture()` dùng `tracing::dispatcher::set_default` trên runtime current_thread (engine spawn cùng luồng), hoặc dùng chung `Capture` qua `support`. Nghiệm thu `acceptance_m5a` dùng cùng cách.

### F8 (P2) Chưa nêu đường dẫn công khai của các module thuần
T0a là black-box nhưng phải gọi `ai::output::parse` (AC-15), `wire::*` (AC-05.a, AC-13.a), `prompt` (AC-19.b–c), `AiLimits`, `AI_*`. Hợp đồng (dòng 245–262) chỉ ghi `pub fn` trong file, không ghi `pub mod ai; pub mod wire/output/prompt` hay re-export ở `lib.rs`.
Sửa: ghi rõ `sendrook_engine::ai::{wire, output, prompt}`, `sendrook_engine::{AiLimits, AI_BODY_LIMIT, …}`, và `ai::context` là `pub(crate)`.

### F9 (P2) Ngữ nghĩa lệnh IPC `ai_send` chưa rõ
Dòng 267 chỉ có "spawn chuyển `AiEvent`…", không nói lệnh có chờ `Engine::ai_send` hay trả về ngay. AC-21.e (dòng 173) đòi `ai.preview_expired` trả về như lỗi IPC `{code,message,detail}`, tức lệnh phải chờ hết phần trước khi request ra wire.
Sửa: ghi "lệnh await `Engine::ai_send`; `Err` trước wire → lỗi IPC; resolve sau sự kiện kết thúc (hoặc ngay khi request ra wire)", và UI chờ invoke ra sao (T0b fake theo cách đó).

### F10 (P2) `wire::body`/`wire::headers` chưa định nghĩa phần thay đổi theo kind
`body(p, model, system, user, max_tokens)` nhận `max_tokens` cho mọi kind, nhưng:
- AC-06.a: body OpenAI là `{model, messages, stream}`, không có `max_tokens`.
- AC-07: body Ollama `{model, messages, stream}`, không có `options`.
- `ai_test_connection` (dòng 257): `max_tokens 1` / Ollama `options.num_predict 1` + system `""`.

Chưa nói khi nào phát `max_tokens`/`options` (OpenAI không bao giờ? Ollama chỉ khi ≠ `AI_MAX_TOKENS`?) và system rỗng có phát không (`"system":""`, message system nội dung rỗng?). T2 và T14 sẽ pin hai hình dạng khác nhau. `headers` cũng chưa ghi thứ tự và giá trị `accept` của OpenAI, trong khi AC-05.a so cả danh sách.
Sửa: bảng nhỏ theo kind trong Hợp đồng › wire (khoá, điều kiện, thứ tự header, giá trị `accept`).

### F11 (P2) Thiếu testid cho mệnh đề UI
- AC-26 có 3 thẻ artifact cùng lúc, mỗi thẻ đều có Copy, nhưng không có testid thẻ (`assistant-artifact` + `data-kind`) để giới hạn `assistant-artifact-copy/-add` (dòng 192–193). `getByTestId` sẽ trả về nhiều phần tử.
- Hàng/`StatusPill` của AC-26.a không có testid hay thuộc tính trạng thái.
- AC-35.a (dòng 225): chưa có ô nhập + nút thêm model, nút xoá, tay kéo. AC-27.c (dòng 199): chưa có ô tên/giá trị của hàng header, nút xoá hàng.
- Hợp đồng › UI (dòng 268) ghi "Testid như các mệnh đề AC-22–AC-27", bỏ sót AC-35.
- › Fluent chưa có key cho nút xoá model/header.

Sửa: bổ sung testid + key vào › UI/› Fluent.

### F12 (P3) Chữ M4R D45 trích không nguyên văn, thiếu các quyết định AC-29 dựa vào
Dòng 301 cắt câu "Ảnh app chụp bằng … WebKit …". AC-29 thực tế dựa vào M4R D45a (chụp headless Chrome), D45c (refs render lại từ `.dc.html`, chính là `render-refs.sh`) và D64 (so theo vùng), nhưng các mã này không có ở Nguồn hay Luật trích.
Sửa: thêm D45a/D45c/D64 vào Nguồn AC-29 + Luật trích (nguyên văn), hoặc chép D45 đủ câu.
