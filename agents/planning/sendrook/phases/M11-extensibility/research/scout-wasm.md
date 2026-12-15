# M11 extensibility — scout: WASM plugin host

## 1. Tóm tắt
- **Engine:** chọn **wasmtime 51.0.1** (phát hành 2026-12-04; 52.0.0-rc.1 ngày 2026-12-05).
  - `rust-version = "1.97.0"`, thấp hơn MSRV 1.98 của workspace nên dùng được.
  - Licence `Apache-2.0 WITH LLVM-exception` đã có trong `deny.toml [licenses].allow`.
  - Bỏ default features (mặc định bật `async`, `component-model`, `threads`, `gc`, `cache`, `wat`, `parallel-compilation`…).
- **ABI:** dùng **core module + JSON vào/JSON ra** (`sr_alloc` + export cho từng kind + import module `sendrook`). Không dùng component model / WIT. Lý do: fixture viết bằng WAT dịch lúc chạy test, CI không cần toolchain wasm.
- **Crate mới `sendrook-plugin`:** đồng bộ, không tokio, không IO. Chỉ phụ thuộc `sendrook-model` + `wasmtime` + `wasmparser` + `serde_json`. Chỉ `sendrook-engine` được phụ thuộc vào nó. Engine làm cầu nối async giống `ChannelHost` / `Engine::run_job` của script.
- **Điểm nối có sẵn:**
  - Auth: `apply_auth` match `Auth` → thêm `Auth::Plugin`, kéo theo `format_version` 11.
  - Template function: `classify` đã xếp mọi `$…` vào `TokenKind::Dynamic`; `dynamic_var` trả `None` thì ra `template.unknown_dynamic`.
  - Importer: `Engine::import_preview` → `sendrook_import::detect` / `parse_file`; `ImportFormat` là `Copy`.
  - Mạng: mẫu `Engine::script_send` (bỏ auth, script, history; vẫn đi qua cookie/proxy/TLS).
- **Bẫy lớn nhất:**
  1. Gọi wasm (tối đa 5 s) bên trong `resolve` khi đang giữ session guard.
  2. Redirect đưa request của plugin ra ngoài host allowlist.
  3. Cranelift JIT cần entitlement `com.apple.security.cs.allow-jit` khi ký/notarize macOS (M13).
  4. `ImportFormat` / `DynamicVar` là `Copy`, không thêm được variant mang `String`.

## 2. Chọn engine (Q1)

| Tiêu chí | **wasmtime 51.0.1** | wasmi 2.0.6 | extism 1.42.0 |
|---|---|---|---|
| Licence | Apache-2.0 WITH LLVM-exception (có trong allow) | MIT OR Apache-2.0 | BSD-3-Clause (crate), kéo wasmtime |
| MSRV | 1.97.0 ✓ | edition 2024 ✓ | theo wasmtime |
| Giới hạn thời gian | **epoch interruption**: đồng hồ thật, phí thấp; có `epoch_deadline_callback` để trừ thời gian host | chỉ có fuel (tất định); muốn đồng hồ thật phải tự `call_resumable` + `OutOfFuel` rồi xem giờ | timeout của extism (wasmtime bên dưới) |
| Giới hạn bộ nhớ | `StoreLimitsBuilder::memory_size(64 MiB)` + `trap_on_grow_failure` | `StoreLimits` tương tự | `memory.max_pages` trong manifest |
| JIT | Cranelift (cần allow-jit trên macOS hardened runtime); Pulley là phương án interpreter | interpreter, không JIT | Cranelift |
| Phụ thuộc kéo theo | ~45–60 crate (cranelift-*, regalloc2, wasmparser, gimli, object, postcard, rustix/mach2…) [INFERENCE] | ~5–8 crate [INFERENCE] | wasmtime 50.0.4 + **wasmtime-wasi** + **ureq** (HTTP riêng, trái AR-40/AR-81) + tracing-subscriber + toml |
| Build sạch / binary | +60–120 s, +8–12 MB release [INFERENCE] | +5–10 s, +1 MB [INFERENCE] | lớn hơn wasmtime |
| Nhịp phát hành | major mỗi tháng, có advisory bảo mật thường xuyên | ổn định | đi sau wasmtime một major |

**Chọn wasmtime.**
- REQUIREMENTS UC56 ghi rõ "(wasmtime)"; đổi engine phải có dòng Key Decision do user chốt.
- Epoch cho giới hạn "5 s / call" đúng nghĩa đồng hồ thật, và trừ được thời gian chờ host giống `Clock` của script (AR-51).
- Được Bytecode Alliance bảo trì, có fuzz 24/7.

**Loại extism:** nó kéo stack HTTP riêng (`ureq`) và WASI, trái AR-40/AR-81; lại đi sau wasmtime một major.

**Phương án dự phòng là wasmi.** Chỉ chuyển nếu user phản đối chi phí build/binary; phải ghi Key Decision. API của wasmi gần như trùng wasmtime nên đổi ít.

Khai báo đề xuất (Cargo.toml gốc):
```toml
wasmtime = { version = "51", default-features = false, features = ["runtime", "cranelift", "std"] }
wasmparser = "0.2xx"   # khớp version wasmtime dùng; đọc custom section manifest + kiểm import
wat = "1"              # chỉ dev-dependency của sendrook-plugin (và engine tests)
```
- Không bật `async`: chạy đồng bộ trên thread blocking.
- Không bật `component-model`, `wat` (runtime), `cache` (cache đĩa), `parallel-compilation` (rayon), `threads`, `gc`.
- `Config` gợi ý:
  - `epoch_interruption(true)`, `consume_fuel(false)`;
  - `max_wasm_stack(512 KiB)`;
  - `wasm_threads(false)`, `wasm_multi_memory(false)`;
  - `memory_reservation` nhỏ để không giữ 4 GiB virtual cho mỗi store [INFERENCE: tên option theo wasmtime ≥ 30].
- Có lựa chọn **Pulley** (`features += ["pulley"]`, `Config::target("pulley64")`): Cranelift biên dịch ra bytecode Pulley rồi interpreter chạy, nên **không cần executable memory** và không cần entitlement allow-jit. Chậm hơn native nhưng plugin auth/faker rất nhẹ. Đề xuất: mặc định native Cranelift. Ghi bẫy allow-jit vào ROADMAP M13; nếu M13 bật hardened runtime mà không muốn entitlement thì đổi sang Pulley.

## 3. ABI (Q2): core module + JSON

**Không chọn component model / WIT (`wasmtime::component::bindgen!`):**
- Fixture phải build bằng `cargo component` / `wit-bindgen` (cần toolchain wasm32-wasip2 trong CI), hoặc viết component bằng WAT với canonical ABI lowering bằng tay (rất dài).
- Feature `component-model` làm tăng thời gian build.
- Người viết plugin bị giới hạn vào ngôn ngữ có wit-bindgen.

**ABI v1 (khai `abi: 1` trong manifest):**

| Phía | Tên | Chữ ký | Ý nghĩa |
|---|---|---|---|
| export | `memory` | memory | bắt buộc |
| export | `sr_alloc` | `(len: i32) -> i32` | host xin vùng nhớ để ghi input / kết quả host fn |
| export (auth) | `sr_auth` | `(ptr, len) -> i64` | input JSON `AuthCall`, trả `(ptr << 32) \| len` của JSON `AuthResult` |
| export (template-function) | `sr_fn` | `(ptr, len) -> i64` | input `{"name":"name"}` → `{"value":"…"}` |
| export (importer) | `sr_import_detect`, `sr_import_parse` | `(ptr, len) -> i64` | detect: `{"score":0..100}`; parse: JSON `{collections, environments, warnings}` |
| import `sendrook` | `log` | `(ptr, len)` | dòng log → console của send (cắt 4 KiB, tối đa 500 dòng như script) |
| import `sendrook` | `var_get` | `(ptr, len) -> i64` | key thô → giá trị thô; `-1` = bị từ chối / không có (mã lỗi đọc qua `last_error`) |
| import `sendrook` | `var_set` | `(kptr, klen, vptr, vlen) -> i32` | 0 = ok, <0 = `plugin.permission_denied` |
| import `sendrook` | `http` | `(ptr, len) -> i64` | JSON `{method, url, headers:[[k,v]], body?}` → JSON `{status, headers, body, truncated}` hoặc `{error:{code,message}}` |

- Host đọc/ghi qua `Memory::data` / `data_mut`, kiểm `ptr + len ≤ memory.data_size`. Vượt biên → `plugin.abi`.
- Mỗi lần gọi tạo một `Store` + `Instance` mới (giống "mỗi job một context" của AR-51). `Module` biên dịch một lần, cache trong `PluginHost` theo sha256.
- **Import whitelist:** khi cài, dùng `wasmparser` duyệt import section. Mọi import không thuộc module `sendrook` (vd. `wasi_snapshot_preview1`) → từ chối `plugin.import_unknown`. Đây là bằng chứng "không fs, không process": không có WASI linker nào được dựng.

**Fixture (Q2/Q6):** file `crates/plugin/tests/fixtures/*.wat`, dịch lúc chạy test bằng `wat::parse_str`.
- Manifest nhúng bằng annotation `(@custom "sendrook-plugin" "{…json…}")`, crate `wat` hỗ trợ annotation `@custom`.
- Test cài từ file ghi bytes ra `tempfile`.
- Fixture cần tối thiểu:
  - `auth_const.wat`: trả header hằng;
  - `auth_echo.wat`: chép input sang output (để kiểm JSON);
  - `auth_http.wat`: ghép prefix hằng + giá trị `var_get("demo.url")` + suffix bằng `memory.copy`, gọi `http`, đặt header từ body;
  - `loop.wat`: `(loop br 0)`;
  - `grow.wat`: `memory.grow` 2000 trang;
  - `wasi.wat`: import `wasi_snapshot_preview1.fd_write`;
  - `fn_const.wat`;
  - `import_const.wat`.

## 4. Gói plugin trên đĩa (Q3)

- **Manifest JSON**: workspace không có crate `toml`, còn `serde_json` thì đã có. Tên `plugin.json`; khi nhúng vào `.wasm` thì là custom section `sendrook-plugin`.
  ```json
  { "id": "cognito-auth", "name": "Cognito Auth", "version": "1.2.0", "abi": 1,
    "description": "…",
    "provides": { "auth": [{ "type": "cognito", "label": "Amazon Cognito",
                             "fields": [{ "key": "client_id", "label": "Client ID", "secret": false }] }],
                  "functions": ["faker.name"], "importers": [{ "label": "Thunder Client", "extensions": [".json"] }],
                  "themes": ["themes/nord.json"] },
    "permissions": { "network": ["*.amazoncognito.com", "cognito-idp.*.amazonaws.com"],
                     "variables": { "prefix": "cognito" }, "secrets": true } }
  ```
  - `id` khớp `^[a-z0-9][a-z0-9-]{0,63}$`.
  - `version` theo semver nhưng chỉ so sánh chuỗi.
  - Field lạ giữ lại qua `#[serde(flatten)] extra` (AR-12).
- **Hai nguồn cài:**
  1. File `.wasm` một tệp: manifest nằm trong custom section `sendrook-plugin`. Không có section → `plugin.manifest_missing`.
  2. Thư mục chứa `plugin.json` + `plugin.wasm` (hoặc `"wasm": "<file>"` trong manifest), kèm `themes/*.json` nếu có. Mọi đường dẫn phải nằm trong thư mục (canonicalize, giống AR-86).
- **Nơi cài:** `<data_dir>/plugins/<id>/` gồm `plugin.json` (luôn ghi ra, kể cả khi nguồn là file đơn) + `plugin.wasm` + themes. Ghi atomic: copy vào thư mục tạm `plugins/.<id>.tmp`, rồi rename (AR-23).
  - `EngineShared::data_dir()` trả `None` → `plugin.no_data_dir` (CLI/test không có data dir).
  - **Bẫy:** `WorkspaceRegistry::set_data_dir` chỉ dời `DB_FILES` + `COOKIES` (hằng trong `crates/engine/src/data_dir.rs`), phải thêm `PLUGINS = "plugins"`.
- **Trạng thái** (`UserSettings.plugins: Vec<InstalledPlugin>`, lưu trong settings.json có revision CAS, phát `settings://changed`):
  `InstalledPlugin { id, version, sha256, enabled: bool, grants: PluginGrants { network: bool, variables: bool, secrets: bool }, source: String (đường dẫn gốc, chỉ để hiển thị "Source"), installed_at }`.
  - Duyệt từng quyền riêng (checkbox trên artboard).
  - "Approve and Enable" = lưu `grants` + `enabled = true`.
  - "Don't Enable" = cài nhưng `enabled = false`, không cấp quyền nào.
  - `sha256` (`ring::digest`) đổi khi cài đè → reset `grants` và `enabled`, phải duyệt lại.
  - CLI đọc cùng settings.json qua `SENDROOK_DATA_DIR`, nên plugin đã duyệt chạy được ở CLI (AR-04: cùng wire).
- **Gỡ:** xoá `<data_dir>/plugins/<id>` + dòng settings. Request còn `Auth::Plugin { plugin: id }` khi gửi → `plugin.not_installed`.

## 5. Điểm nối với code hiện có (Q4)

### 5.1 Auth
- Model: `Auth` (`crates/model/src/auth.rs`) là `#[serde(tag = "type", rename_all = "snake_case")]`. Thêm `Plugin(PluginAuth { plugin: String, kind: String, fields: Vec<KeyValue>, extra: Extra })` → YAML `type: plugin`.
- `crates/workspace/src/lib.rs`: `uses_auth` đã coi mọi auth khác `Inherit`/`None` là format 4. Nhưng bản cũ đọc `type: plugin` sẽ lỗi parse (AR-13), nên cần **`PLUGIN_FORMAT_VERSION = 11`** + `uses_plugin_auth(ws)` trong khối nâng `format_version`; `CURRENT_FORMAT_VERSION` (model `lib.rs`, hiện 10) lên 11. Có test round-trip AR-22.
- Engine: `effective_auth` không đổi (Inherit vẫn đi ngược lên). Trong `apply_auth` thêm arm `Auth::Plugin(a)`:
  1. Nội suy `fields` bằng template như các auth khác. Secret của user đặt vào config qua `{{var}}` không cần quyền `secrets`.
  2. `self.run_plugin(PluginCall::Auth { … }, ctx, cancel).await?`.
  3. Đổ `AuthResult { headers, query, secrets }` vào `Rows`.
  4. **Mọi giá trị header/query do plugin sinh đều vào `out.secrets`**, nên console/history che theo AR-83.
  5. Header đi với `HeaderOriginKind::Auth`; header user đã gõ vẫn thắng (`auth.header_overridden`).
- **Không** đi qua `WireAuth` (cái đó chỉ dành cho Digest/SigV4 tính lại mỗi hop trong http). Plugin auth là một lần mỗi send, nên `wire_auth` không đổi.
- Dịch: `auth.ftl` en/vi; mã `plugin.*` vào `ERROR_CODES` + `errors.ftl`.
- Export: `postman.rs` / `har.rs` match `Auth` → `Auth::Plugin` thành warning `export.auth_dropped` [INFERENCE: tên code theo mẫu, cần kiểm khi plan]. Các match đầy đủ khác (`import/src/export/*`, test M4C) cũng phải thêm arm.

### 5.2 Template function (`{{$faker.name}}`)
- `classify` đã trả `TokenKind::Dynamic` cho mọi `$…`, nên tokenizer TS `tokenizeTemplate` và fixture `tokens.json` **không đổi**.
- `resolve` → arm `TokenKind::Dynamic` → `dynamic_var(&t.name)`; `None` → `template.unknown_dynamic`. `DynamicVar` là `Copy`, không chứa được tên.
- **Đề xuất (giữ template thuần, AR-02):**
  - Tên có dấu chấm (`$<ns>.<fn>`) là function của plugin.
  - Thêm `References.functions: Vec<String>`: mỗi lần xuất hiện một phần tử, đúng thứ tự resolve, cùng điểm dừng budget.
  - Thêm `TemplateValues.functions: Option<&'a mut dyn FnMut(&str) -> Option<String>>`. `None` trả về → giữ token + `template.unknown_dynamic`.
  - `analyze` không cảnh báo tên có chấm; engine tự thêm `plugin.function_unknown` khi không plugin nào đang bật cung cấp tên đó.
- **Engine tính trước:** gọi `references()` → chạy plugin cho từng lần xuất hiện **trên thread blocking, ngoài session guard** → hàng đợi giá trị → closure `functions` pop dần.
  - Lý do: `resolve(self, &s, …)` trong `send.rs` (vd. `Engine::script_send`) chạy trong async **khi đang giữ session guard**. Gọi wasm 5 s ở đó sẽ chặn worker tokio và có nguy cơ deadlock nếu host fn cần session.
  - Mỗi lần xuất hiện cho giá trị mới, giống luật của `$uuid`.
- Template function **không có host fn mạng/biến** ở v1: tính thuần. Manifest khai `functions` mà xin quyền mạng thì quyền chỉ áp cho auth.
- Bẫy: `TemplateValues` được dựng bằng struct literal ở engine (`vars.rs`, `send.rs`) và trong test template; thêm field là vỡ hết chỗ đó.

### 5.3 Importer
- Luồng: `Engine::import_preview` / `import_preview_paths` (`crates/engine/src/import.rs`) → `blocking(sendrook_import::detect + parse_file)` → `Loaded { result: Ok((format, imported)) }` → `pend`.
- Đề xuất:
  - Nếu `detect` trả `ImportError` (không nhận ra), engine hỏi từng importer plugin đang bật (`sr_import_detect`, lấy score cao nhất > 0), rồi `sr_import_parse`.
  - JSON ra deserialize thành model `Collection` / `Environment` (strict, AR-12 giữ field lạ), cộng `Diagnostic` warnings. Plugin **không** trả `secrets`.
- `ImportFormat` (model `interop.rs`) là `Copy` + unit variants: thêm `Plugin` dạng unit, còn id plugin đặt ở field riêng của nguồn trong `ImportBatch` (vd. `ImportSource.plugin: Option<String>`). Không làm `ImportFormat::Plugin(String)` vì sẽ mất `Copy` và vỡ mọi match.
- `sendrook-import` (thuần) không đổi. Plugin chạy ở engine, nên không phải sửa `FORBIDDEN_IN_PURE`.

### 5.4 Theme từ plugin
- Theme là dữ liệu, không cần wasm: `provides.themes` trỏ tới file JSON trong gói. Khi cài, engine đọc và kiểm theo cùng schema với theme file của UC60. `Theme` (`crates/model/src/user.rs`) hiện chỉ có `System|Light|Dark`; UC60 cần mở rộng (thuộc scout-ui).
- Gỡ plugin đang cấp theme đang dùng → quay về `Theme::System`.

### 5.5 Mạng qua Sendrook
- Engine dựng hàm `plugin_send(id, ctx, spec, cancel)` theo mẫu `Engine::script_send`: request rỗng, `Auth::None`, không script, không history, có cookie jar / proxy / verify TLS, có một console entry riêng.
- Allowlist kiểm **trước khi gửi**, trong `sendrook-plugin::grants::host_allowed(globs, url)` (thuần, unit test được):
  - scheme `http`/`https`;
  - host so khớp không phân biệt hoa thường, bỏ qua port;
  - `*` khớp ≥ 1 nhãn DNS nguyên vẹn; `*.x.com` không khớp apex `x.com`;
  - IP chỉ khớp chính xác.
- **Redirect:** đặt `follow_redirects = false` cho send của plugin, plugin nhận 3xx và tự quyết; nếu muốn follow thì kiểm allowlist từng hop. Nếu không, redirect sẽ thoát allowlist.
- Giới hạn: body response 8 MiB (`truncated`, như `BODY_LIMIT` của script); tối đa 20 request / lần gọi. Thời gian chờ mạng **không** tính vào 5 s (xem §6).

### 5.6 Biến
- `var_get` / `var_set` với key bắt đầu `<prefix>.` cần grant `variables`. Ghi vào overlay global trong bộ nhớ của session (`s.script_vars.globals`), dùng chung `Engine::apply_writes` với `VarScope::Global`: không ghi file, không vào keychain, `{{cognito.token}}` dùng được cho request sau, mất khi đóng app.
- `var_get` key không có prefix: cần grant `secrets`, đọc giá trị đã resolve (kể cả secret row; nạp qua `secret_fills` như `script_send`). Không có grant → `plugin.permission_denied`.
- `var_set` key không có prefix: luôn bị từ chối.
- Giá trị đọc được qua `secrets` được cộng vào `AuthApplied.secrets` để che.

## 6. Thời gian, bộ nhớ, huỷ

- Mỗi `Store` có `PluginState { limits: StoreLimits, host_us: u64, started: Instant, cancelled: Arc<AtomicBool>, … }`.
  - `store.limiter(|s| &mut s.limits)` với `StoreLimitsBuilder::new().memory_size(64 << 20).memories(1).tables(1).table_elements(10_000).instances(1).trap_on_grow_failure(true)`.
  - Module khai `initial` > 64 MiB → lỗi lúc instantiate → `plugin.memory`.
- **Epoch:** một std thread `epoch_ticker` (khởi động lười, sống cùng `PluginHost`) gọi `engine.increment_epoch()` mỗi 10 ms. `store.set_epoch_deadline(1)` + `store.epoch_deadline_callback(|ctx| …)`, mỗi tick callback kiểm:
  - `cancelled` → trap `plugin.cancelled` (AR-34);
  - `started.elapsed() - host_us > timeout` → trap `plugin.timeout`;
  - còn lại → `Ok(UpdateDeadline::Continue(1))`.
- Host fn (`http`) cộng thời gian chờ vào `host_us`, tương đương `Clock` pause/resume của `sendrook_script`.
- `Limits { timeout_ms: 5000, memory_bytes: 64 MiB }` của plugin đặt trong `SharedOptions.plugin_limits`, để test dùng 200 ms (theo mẫu `script_limits`).
- Ánh xạ trap: `Trap::Interrupt` → timeout/cancelled; lỗi grow → `plugin.memory`; `unreachable` / out-of-bounds / ABI sai → `plugin.error` (kèm `owner = plugin id`).

## 7. Trust và bảo mật (Q5)

- **Quan hệ với M5A:** workspace trust (`trust.rs`: `TrustedWorkspace`, `UserSettings.trusted_workspaces`, `ScriptGate`) chặn **code đến từ workspace**. Plugin là code người dùng cài trên máy, được duyệt riêng (grants + sha256).
  - Plugin auth/function chạy **bất kể workspace trust**, giống auth có sẵn.
  - Workspace chỉ chứa *tham chiếu* (`plugin: cognito-auth`) và config, không bao giờ cài được plugin: không auto-install, không tải từ mạng.
  - Tham chiếu tới plugin chưa cài / chưa bật → `plugin.not_installed` / `plugin.disabled`.
- **Luật AR liên quan:**
  - AR-01/03: crate mới chỉ để engine dùng; app/CLI chỉ gọi engine.
  - AR-02: `sendrook-plugin` không tokio, không IO đĩa (engine đọc file rồi đưa bytes vào).
  - AR-04: UI không chạy plugin.
  - AR-70/71: lỗi dùng `thiserror`, không `unwrap`.
  - AR-72: log không ghi giá trị.
  - AR-81: tương tự, "không fs/process, mạng chỉ qua engine".
  - AR-83/AR-80: che secret.
  - AR-84: capability Tauri mới chỉ cho lệnh `plugin_*`.
- **Đề xuất thêm luật mới AR-87:** "Plugin WASM: chỉ import module `sendrook`, không WASI; mạng qua engine theo host allowlist đã duyệt, không follow redirect ra ngoài allowlist; mỗi lần gọi một store mới, 5 s đồng hồ thật trừ thời gian chờ host, 64 MiB; duyệt theo sha256." Phải ghi Key Decision (user) trước khi sửa ARCHITECTURE.
- **Layering (`crates/engine/tests/layering.rs`):**
  - thêm `("sendrook-plugin", {"sendrook-model"})` vào `allowed()`;
  - engine được dùng `sendrook-plugin`;
  - `FORBIDDEN_IN_PURE` thêm `("sendrook-plugin", "tokio")`;
  - test mới: "chỉ `sendrook-plugin` phụ thuộc trực tiếp `wasmtime`", theo mẫu `only_the_engine_has_a_normal_hyper_dependency_with_server` / luật gix của M10;
  - chạy `ac22b_cargo_deny_licenses_and_bans_pass` với wasmtime đã resolve.

## 8. Chiến lược test (Q6)

| Mục | Cách |
|---|---|
| Cài file / thư mục | WAT có `@custom` → bytes → tempdir; thư mục có `plugin.json`; trường hợp hỏng: thiếu manifest, `abi` ≠ 1, thiếu export của kind, import `wasi_*`, `id` sai, đường dẫn trong manifest thoát ra ngoài thư mục |
| Timeout | `loop.wat`, `plugin_limits.timeout_ms = 200` → `plugin.timeout` trong 200 ms–2 s; thêm một test host `http` chờ 400 ms rồi trả, plugin vẫn xong (không tính thời gian host) |
| Memory | `grow.wat` → `plugin.memory`; module khai `(memory 2000)` → lỗi khi instantiate |
| Huỷ | gọi `loop.wat`, huỷ token sau 50 ms → `plugin.cancelled` |
| Quyền | `auth_http.wat` với grant network tắt → `plugin.permission_denied`; host ngoài glob → bị từ chối; server local trả 302 sang host khác → không follow; `var_set("other.x")` bị từ chối; `var_get` secret không có grant bị từ chối |
| Glob | unit test thuần `host_allowed` (apex, nhiều nhãn, `*` ở giữa, hoa thường, port, IP) |
| Auth e2e (demo) | engine test: cài `auth_http.wat` từ file → duyệt → send tới server local (AR-101) → header có mặt, `origin = Auth`, console/history hiển thị `***`; CLI `sendrook send` với `SENDROOK_DATA_DIR` cô lập → cùng wire |
| Format | YAML `type: plugin` round-trip, `format_version: 11`, bản 10 mở chỉ-đọc |
| Template | test thuần `references().functions` + `resolve` với closure; engine: thiếu plugin → `plugin.function_unknown` |
| Importer | `import_const.wat` → `ImportBatch` có `plugin` = id, warnings giữ `location` |

## 9. Ước lượng AC cho UC56

| Nhóm | AC |
|---|---|
| Crate + layering + cargo deny | 2 |
| Cài từ file, từ thư mục, lỗi manifest/ABI/import | 3 |
| Duyệt / không bật / duyệt từng quyền / sha đổi thì duyệt lại | 2 |
| Bật-tắt, gỡ (`plugin.not_installed`), dời data dir | 2 |
| Limits: timeout (trừ thời gian host), memory, cancel | 3 |
| Sandbox: không WASI / fs / process | 1 |
| Mạng: allowlist, chặn redirect, qua cookie/proxy/TLS | 2 |
| Biến theo prefix, đọc secret có điều kiện, che giá trị | 2 |
| Auth: model + format 11 + `apply_auth` + che + CLI cùng wire | 4 |
| Template function | 2 |
| Importer plugin | 2 |
| Theme trong gói (phần dính UC60) | 1 |
| Log / lỗi plugin hiện trên console | 1 |
| UI: danh sách, chi tiết, thẻ quyền, bảng info, Install from File… | 3 |
| Demo e2e | 1 |
| **Tổng UC56** | **≈ 31 (28–34)** |

Cộng UC60 (≈ 6–8) và UC64 (≈ 8–10), cả phase ≈ 45–52 AC, vượt trần ~40 AC/phase (tiền lệ tách M5).
**Đề xuất tách:**
- **M11A-plugin-host**: host + cài/duyệt + limits + auth + demo, ≈ 26 AC.
- **M11B-extensions**: template function + importer + theme (UC60) + template request/snippet (UC64), ≈ 25 AC.

## 10. Bổ sung bản đồ (đề xuất cho `docs/knowledge/modules/plugin.md` + INDEX)

- **Thêm auth type từ plugin:** `Auth::Plugin` (model `auth.rs`) → `PLUGIN_FORMAT_VERSION` + `uses_plugin_auth` (workspace `lib.rs`, khối nâng `format_version`) → arm trong `apply_auth` (engine `auth.rs`) gọi `Engine::run_plugin` → `out.secrets` gồm mọi giá trị sinh ra → arm export (`import/src/export/postman.rs`, `har.rs`) → `auth-fields.ts` / `AuthEditor.svelte` đọc `provides.auth[].fields` → `auth.ftl` en/vi.
- **Thêm host fn:** import `sendrook.<name>` trong `Linker` (`sendrook-plugin`) → kiểm grant ở `grants.rs` → method trên trait `PluginHost` → cầu nối engine (mẫu `ChannelHost` + vòng `select!` của `Engine::run_job`) → mã `plugin.*` vào `ERROR_CODES` + `errors.ftl`.
- **Thêm plugin kind:** `provides.<kind>` trong manifest → kiểm export lúc cài → `PluginCall::<Kind>` → điểm gọi trong engine.
- **Thêm giới hạn:** field trong `PluginLimits` → `SharedOptions.plugin_limits` → callback epoch hoặc `StoreLimits`.
- **Bẫy:**
  - không gọi wasm trong `resolve` khi giữ session guard; tính trước qua `References.functions`;
  - `DynamicVar` / `ImportFormat` là `Copy`, không thêm variant mang dữ liệu;
  - struct literal `TemplateValues` ở engine/test vỡ khi thêm field;
  - redirect thoát allowlist;
  - `set_data_dir` phải dời `plugins/`;
  - Cranelift JIT + hardened runtime macOS cần `com.apple.security.cs.allow-jit`, nếu không thì dùng Pulley;
  - wasmtime ra major mỗi tháng và có advisory: `cargo deny advisories` có thể đỏ, phải nâng major (API đổi);
  - mỗi store dự trữ virtual memory lớn nếu không chỉnh `memory_reservation`;
  - cài đè cùng id phải reset grants (so sha256).
- **Verify:** `cargo test -p sendrook-plugin`, `cargo test -p sendrook-engine --test layering`, `cargo deny check licenses bans advisories`, engine acceptance `m11`.

---

## Tóm tắt
- **Engine:** chọn wasmtime 51.0.1. MSRV 1.97 nằm trong mức 1.98 của workspace; licence `Apache-2.0 WITH LLVM-exception` đã có trong allow-list. Bỏ default features, chỉ giữ `runtime,cranelift,std`.
  - Epoch interruption cho đúng "5 s mỗi lần gọi" theo đồng hồ thật, và trừ được thời gian chờ host. `StoreLimits` cho trần 64 MiB.
  - wasmi 2.0.6 là phương án dự phòng (nhẹ, không JIT), nhưng đổi thì phải có Key Decision của user vì UC56 ghi rõ wasmtime.
  - Loại extism: nó kéo `ureq` và WASI, trái AR-40/AR-81.
- **ABI:** core module + JSON, không dùng WIT/component. Mọi fixture viết bằng WAT, dịch lúc test qua dev-dep `wat`, CI không cần toolchain wasm. Cài plugin thì từ chối mọi import ngoài module `sendrook`, tức không có WASI.
- **Gói plugin:** `.wasm` có manifest JSON trong custom section `sendrook-plugin`, hoặc thư mục `plugin.json` + `plugin.wasm`. Cài vào `<data_dir>/plugins/<id>/`; trạng thái lưu ở `UserSettings.plugins` (bật/tắt, quyền duyệt riêng từng mục, sha256). Cài đè làm sha256 đổi thì phải duyệt lại.
- **Crate mới `sendrook-plugin`:** đồng bộ, không tokio, chỉ engine phụ thuộc. Cập nhật `layering.rs` và thêm test "chỉ crate này kéo wasmtime".
- **Điểm nối:**
  - Auth: thêm arm `Auth::Plugin` trong `apply_auth`; mọi giá trị plugin sinh ra vào `secrets` để bị che. Không đụng `WireAuth`. `format_version` lên 11.
  - Template function: `{{$ns.fn}}` đã được tokenize là `Dynamic`. Thêm `References.functions` và closure `TemplateValues.functions`; engine chạy plugin trước, ngoài session guard.
  - Importer: chỉ dùng plugin khi `sendrook_import::detect` không nhận ra file. Thêm `ImportFormat::Plugin` dạng unit, id plugin để ở field riêng.
- **Mạng:** đi theo mẫu `Engine::script_send`, có allowlist host glob, **không follow redirect**, body tối đa 8 MiB.
- **Biến:** đọc/ghi được key có prefix riêng của plugin (lưu overlay global trong bộ nhớ). Đọc key khác cần quyền secrets.
- **Trust:** plugin chạy không phụ thuộc workspace trust, vì là code người dùng tự cài; workspace chỉ tham chiếu được, không cài được plugin. Đề xuất luật mới AR-87 (cần Key Decision).
- **Rủi ro:**
  - Build sạch có thể tăng +60–120 s và release binary +8–12 MB `[INFERENCE]`.
  - Trên macOS, khi bật hardened runtime (M13), Cranelift JIT cần entitlement allow-jit; không muốn thì đổi sang Pulley.
  - wasmtime ra major mỗi tháng và có advisory, `cargo deny` có thể đỏ.
  - Nếu gọi wasm trong `resolve` khi đang giữ session guard thì có thể deadlock.
  - Redirect có thể đưa request ra ngoài allowlist.
  - `set_data_dir` hiện chưa dời thư mục `plugins/`.
- **Ước AC:** UC56 khoảng 31 (28–34). Cả phase khoảng 45–52, vượt trần 40, nên đề xuất tách thành **M11A-plugin-host** (≈26 AC: host, cài/duyệt, giới hạn, auth, demo) và **M11B-extensions** (≈25 AC: template function, importer, theme UC60, template request UC64).