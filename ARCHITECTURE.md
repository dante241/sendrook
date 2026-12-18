# ARCHITECTURE — Sendrook (system design + luật cứng)

> Hợp đồng kiến trúc. Mọi phase PHẢI tuân theo. Muốn đổi một luật `AR-xx` → ghi dòng mới vào Key Decisions trong `PROJECT.md` (Ai quyết = `user`) rồi mới sửa file này. Code lệch luật = lỗi review, không phải "tuỳ biến".
> Trạng thái: **ĐÃ CHỐT** bởi user 2026-11-15 (toàn bộ luật; các điểm đánh đổi: chuẩn Postman, workspace trust, biến thiếu = warning, history có giới hạn, MIT OR Apache-2.0).

## 1. Bức tranh tổng

```mermaid
graph TD
  UI[app/ui Svelte 5] -- IPC typed --> APP
  subgraph L6b[L6b composition root]
    APP[app/src-tauri<br/>Tauri commands + events]
    CLI[sendrook-cli<br/>send / run / load / mock]
  end
  PLAT[L6a sendrook-platform<br/>keychain + age, ShellPath, protocol registry]
  subgraph L5[L5 tính năng]
    AI[ai]
    MOCK[mock]
    LOAD[load]
    MON[monitor]
    REP[report]
    MCPS[mcp-server<br/>local MCP server]
  end
  ENG[L4 sendrook-engine<br/>pipeline + facade API]
  subgraph L3[L3 giao thức]
    GRPC[grpc]
    MCP[mcp<br/>client + server dispatcher]
    MQTT[proto-mqtt]
  end
  subgraph L2[L2 infra - có IO]
    HTTP[http<br/>hyper + rustls, cookie jar, proxy/PAC]
    STORE[storage<br/>SQLite history, cookie files, secret ports, data dir]
    WS[workspace<br/>file YAML, watcher]
    SCR[script<br/>rquickjs sandbox]
    GIT[git]
    PLUG[plugin<br/>wasmtime]
    PROC[process<br/>tiến trình con]
  end
  subgraph L1[L1 thuần - không IO]
    TPL[template]
    AUTH[auth]
    IMP[import]
    SPEC[spec]
    I18N[i18n]
    SOAP[soap]
  end
  MODEL[L0 sendrook-model]
  TS[dev sendrook-test-support<br/>chỉ dev-dependency]
  APP & CLI --> ENG & PLAT
  APP --> AI & MON
  APP & CLI --> MOCK & LOAD & REP & MCPS
  AI & MOCK & LOAD & MON & REP & MCPS --> ENG
  MCPS --> MCP & HTTP & STORE
  PLAT --> STORE & PROC & MQTT
  ENG --> GRPC & MCP
  ENG --> HTTP & STORE & WS & SCR & GIT & PLUG & PROC
  ENG --> TPL & AUTH & IMP & SPEC & I18N & SOAP
  GRPC & MCP --> HTTP
  HTTP --> AUTH
  SPEC --> IMP
  MQTT & L2 & L1 --> MODEL
  TS -.-> STORE & SOAP & MODEL
```

- Thứ tự lớp và cạnh được phép đúng như AR-01 và bảng [Crate → được phép phụ thuộc](#crate--được-phép-phụ-thuộc); sơ đồ chỉ vẽ các cạnh chính.
- `sendrook-auth` là crate **thuần** (không IO/async; giờ, nonce, entropy là tham số). `sendrook-http` phụ thuộc nó để tính Digest/SigV4 mỗi hop (`ResolvedRequest.auth: WireAuth`). Token OAuth2 do engine lấy qua `sendrook_http::send`.
- Cookie jar (`sendrook_http::CookieJar`) nằm trong http; file jar lưu qua port `CookieFiles` của `sendrook-storage` (`DirCookieFiles`, `<data dir>/cookies/<ws>.json`). History là SQLite (`sendrook_storage::History`) sau port `HistoryStore`. Hai adapter này engine mở qua hàm của `storage` vì data dir đổi được lúc chạy (xem [Seam platform](#seam-platform)).
- Secret store: port `SecretStore` / `SecretStores` ở `storage`; keychain theo OS và file age ở `platform` (`sendrook_platform::secrets`). Engine không có store mặc định: app và cli dựng `PlatformSecretStores` / `stores_for_mode` rồi truyền vào `SharedOptions::new(stores)` (AR-80).
- Giao thức phiên ngoài engine (vd MQTT ở `proto-mqtt`) cài `sendrook_model::protocol_api::Protocol` và được đăng ký một lần trong `sendrook_platform::protocols::registry()`; app và cli truyền registry vào `SharedOptions.protocols`.
- `sendrook-mcp` (L3) chứa client MCP và cả dispatcher server không gắn transport (`sendrook_mcp::server`: `Dispatcher`, `answer_http`, `serve_lines`; kiểm Host/Origin/token/kích thước là việc của nơi gọi); nhãn "(client)" ở AR-01 chỉ nêu phần client, dispatcher server cũng nằm ở crate này. MCP server cục bộ (`mcp-server`, L5) và agent của `ai` (L5, chỉ dùng `Tools`) nối với composition root qua các port sau (AR-06):

| Port (khai ở) | Cài đặt | Nơi dựng |
|---|---|---|
| `Tools` (`mcp`, `sendrook_mcp::server`) | `Toolbox` (`mcp-server`) | app (`AppState.mcp_tools`, phục vụ qua `McpServer` và truyền cùng `Arc` vào `AiService::with_tools`), cli (`serve_stdio_blocking`) |
| `Workspaces` (`mcp-server`) | `AppWorkspaces` (app, `mcp_asks.rs`); `OneWorkspace` (`mcp-server`, cho cli) | app, cli |
| `PermissionAsker` (`mcp-server`) | `AppAsker` (app, `mcp_asks.rs`); `NoAsker` (`mcp-server`, cho cli: mọi lần gửi bị từ chối) | app, cli |

## 2. Luật phân lớp + phụ thuộc

| ID | Luật |
|---|---|
| AR-01 | Thứ tự từ trong ra: **L0** `model` · **L1** thuần: `template`, `auth`, `import`, `spec`, `i18n`, `soap` · **L2** infra: `http`, `storage`, `workspace`, `script`, `git`, `plugin`, `process` · **L3** giao thức: `proto-*`, `grpc`, `mcp` (client) · **L4** `engine` · **L5** tính năng: `ai`, `mock`, `load`, `monitor`, `report`, `mcp-server` (MCP server cục bộ); `mcp-server` và `ai` (M12C) được phụ thuộc thêm `mcp` ở L3 · **L6a** `platform` · **L6b** composition root: `app/src-tauri`, `cli` · **dev** `sendrook-test-support` (chỉ được là dev-dependency). Phụ thuộc chỉ đi vào trong. Các crate L3 không phụ thuộc lẫn nhau, cũng không phụ thuộc engine hay storage. Cạnh cùng lớp chỉ có ở L1/L2 (vd `spec → import`, `http → auth`). Không vòng. |
| AR-02 | `sendrook-model`, `sendrook-template`, `sendrook-import`, `sendrook-auth` **không IO, không async, không tokio**: input → output thuần, test bằng unit test thường. `sendrook-auth` (M3B) nhận giờ/nonce/entropy làm tham số, test bằng vector RFC/AWS; chỉ phụ thuộc `sendrook-model`. |
| AR-03 | app và cli được phụ thuộc engine, các crate L5 chúng dùng, và `platform`. Không còn giới hạn "chỉ engine". Ngoài ra chỉ `model` (cho type); không gọi thẳng `http`/`workspace`/`storage`/`process`. |
| AR-04 | Frontend (Svelte) **không chứa nghiệp vụ**: không nội suy biến, không dựng request, không chạy script, không parse import. Chỉ sửa model và hiển thị. Cùng một collection gửi qua GUI và qua CLI phải ra cùng một wire request. |
| AR-05 | Một Cargo workspace, một `Cargo.lock`, `edition = "2024"`, MSRV = Rust stable mới nhất − 2 bản, khai `rust-version`. Dependency chung khai ở `[workspace.dependencies]`. |
| AR-06 | **Composition root**: chỉ L6 (`app/src-tauri`, `cli`, cùng adapter dựng sẵn trong `platform`) dựng adapter (keychain, SQLite, runtime, registry giao thức) và nối các module. Crate thư viện nhận `Arc<dyn Port>` qua constructor, không tự dựng adapter. Port (trait) khai ở lớp **cần** nó, không ở adapter cài nó. |
| AR-07 | **Không global state**: code không phải test không có `static` khả biến (`Mutex`/`RwLock`/`Atomic*`/`HashMap` trong `OnceLock`/`LazyLock`). State là field của struct sở hữu vòng đời của nó, dựng ở composition root rồi truyền xuống. `LazyLock<Regex>` chỉ-đọc và hằng số thì được. |
| AR-08 | **Process**: chỉ crate `process` (L2) được tạo tiến trình con (`std::process::Command`, `tokio::process`); crate khác gọi qua nó. PATH của shell người dùng do `platform` tìm và truyền vào, không đọc lại ở từng nơi. |

Luật AR-01/03 được kiểm bằng test `cargo metadata` trong CI (fail nếu crate dưới phụ thuộc crate trên): `crates/engine/tests/layering.rs` (`allowed()`, `FORBIDDEN_IN_PURE`) và module `layering/arch.rs` (bảng dưới = `allowed()`, hằng `LAYERS` = cột "Lớp", mọi cạnh đi vào trong, crate L3 không phụ thuộc nhau/engine/storage, app/cli chỉ phụ thuộc engine, model, L5, `platform`). Thêm/bớt cạnh `sendrook-*` thì sửa `allowed()`, `LAYERS` và bảng này trong cùng một commit.

## Crate → được phép phụ thuộc

Một hàng mỗi package của workspace; cột 3 là dependency `sendrook-*` thường/build được phép (dev-dependency không tính), `—` = không có.

| Crate | Lớp | Được phép phụ thuộc |
|---|---|---|
| sendrook-model | L0 | — |
| sendrook-template | L1 | sendrook-model |
| sendrook-auth | L1 | sendrook-model |
| sendrook-import | L1 | sendrook-model |
| sendrook-spec | L1 | sendrook-model, sendrook-import |
| sendrook-i18n | L1 | sendrook-model |
| sendrook-soap | L1 | sendrook-model |
| sendrook-http | L2 | sendrook-model, sendrook-auth |
| sendrook-storage | L2 | sendrook-model |
| sendrook-workspace | L2 | sendrook-model |
| sendrook-script | L2 | sendrook-model |
| sendrook-git | L2 | sendrook-model |
| sendrook-plugin | L2 | sendrook-model |
| sendrook-process | L2 | — |
| sendrook-grpc | L3 | sendrook-model, sendrook-http |
| sendrook-mcp | L3 | sendrook-model, sendrook-http |
| sendrook-proto-mqtt | L3 | sendrook-model |
| sendrook-engine | L4 | sendrook-model, sendrook-workspace, sendrook-http, sendrook-import, sendrook-i18n, sendrook-template, sendrook-auth, sendrook-storage, sendrook-script, sendrook-grpc, sendrook-mcp, sendrook-soap, sendrook-spec, sendrook-git, sendrook-plugin, sendrook-process |
| sendrook-ai | L5 | sendrook-engine, sendrook-model, sendrook-http, sendrook-import, sendrook-script, sendrook-mcp |
| sendrook-load | L5 | sendrook-engine, sendrook-model |
| sendrook-mock | L5 | sendrook-engine, sendrook-model, sendrook-spec, sendrook-workspace |
| sendrook-mcp-server | L5 | sendrook-engine, sendrook-model, sendrook-mcp, sendrook-http, sendrook-storage |
| sendrook-monitor | L5 | sendrook-engine, sendrook-model |
| sendrook-report | L5 | sendrook-engine, sendrook-model |
| sendrook-platform | L6a | sendrook-model, sendrook-storage, sendrook-process, sendrook-proto-mqtt |
| sendrook-cli | L6b | sendrook-engine, sendrook-load, sendrook-mcp-server, sendrook-mock, sendrook-model, sendrook-platform, sendrook-report |
| sendrook-app | L6b | sendrook-ai, sendrook-engine, sendrook-load, sendrook-mcp-server, sendrook-mock, sendrook-model, sendrook-monitor, sendrook-platform, sendrook-report |
| sendrook-test-support | dev | sendrook-model, sendrook-soap, sendrook-storage |

Hạng dùng khi so cạnh: L0 = 0 … L5 = 5, L6a = 6, L6b = 7, dev = 8. Một cạnh chỉ được tới hạng ≤ hạng của crate; bằng hạng chỉ cho L1/L2. app/cli → `platform` hợp lệ vì L6b > L6a.

## Seam platform

Chỗ nối với hệ điều hành (kiểu `core/ARCHITECTURE.md` của TablePro): port khai ở crate cần nó, adapter theo từng OS nằm ở `platform`, composition root dựng adapter rồi truyền vào.

| Port (khai ở) | Adapter | Nơi dựng |
|---|---|---|
| `SecretStore`, `SecretStores` (`storage`) | `KeyringStore` / `keychain()` (keychain theo OS), `AgeFileStore` + `FallbackStore` (file `secrets.age`), `PlatformSecretStores`, `stores_for_mode` (`platform`); `MemoryStore`, `UnavailableStore` (`storage`, cho test và máy không có store) | `app/src-tauri` (`AppOptions::secret_stores`, bản chạy thật là `PlatformSecretStores::new()`; test app dùng store trong bộ nhớ), `cli` (`stores_for_mode`); truyền vào `SharedOptions::new(stores)`. Store máy (keychain, không theo workspace) cho token MCP server: `McpAppOptions.secrets` ở app, `sendrook_mcp_server::read_token` ở cli |
| `Protocol`, `ProtocolRegistry` (`model`, `protocol_api`) | `MqttProtocol` (`proto-mqtt`), danh sách ở `sendrook_platform::protocols::registry()` | `app/src-tauri`, `cli`; truyền vào `SharedOptions.protocols` |
| `HistoryStore` (`storage`) | `History` (SQLite, `storage`) | engine (`EngineShared::new`) mở qua `sendrook_storage::History::open` ở data dir đang dùng. Ngoại lệ của AR-06: adapter gắn với data dir vẫn do engine mở qua hàm của `storage` vì data dir đổi được lúc chạy; không thêm adapter loại này mà không có port trong `SharedOptions`. Test thay bằng `Engine::with_history_store`. |
| `CookieFiles` (`storage`) | `DirCookieFiles` (`storage`) | engine (`cookies.rs`) mở theo data dir đang dùng, cùng ngoại lệ như `History` |
| `DataDirFs` (`storage`) | không có adapter chạy thật: là hook chèn lỗi cho test (`SharedOptions.data_dir_fs`, `None` khi chạy thật); việc chuyển data dir do `sendrook_storage::data_dir::start` làm | test |
| PATH của shell người dùng | `ShellPath` (`platform`) | `app/src-tauri`, `cli`; truyền cho `process` |

## 3. Mô hình dữ liệu (model)

```
Workspace { id, name, format_version, settings }
 └─ Collection { id, name, auth?, scripts, variables }
     └─ Item = Folder { id, name, auth?, scripts, variables, children: [Item] }
             | Request { id, name, kind, method, url, params, headers, body, auth?, scripts, settings,
                         realtime?, grpc?, mcp?, graphql_ws?, socketio? }
Environment { id, name, variables: [Variable] }
Variable { key, value, enabled, secret: bool, description? }
Auth = Inherit | None | Basic | Bearer | ApiKey | Digest | OAuth2 { grant, ... }
Body = None | Raw { lang, text } | FormUrlEncoded [..] | Multipart [..] | Binary { path } | GraphQL { query, variables, operation_name }
RequestKind = Http | GraphQL | WebSocket | Sse | Grpc | Mcp | Socketio
```

| ID | Luật |
|---|---|
| AR-10 | Mọi thực thể có `id` là **ULID** sinh khi tạo, không đổi khi rename/move. History, runner, tab GUI tham chiếu bằng id, không bằng đường dẫn. |
| AR-11 | `Auth::Inherit` là mặc định của Request/Folder: tìm ngược lên folder cha → collection. |
| AR-12 | Model giữ **field lạ** khi load (`#[serde(flatten)] extra`) và ghi lại nguyên vẹn → file do bản Sendrook mới hơn hoặc người dùng sửa tay không bị mất dữ liệu. |
| AR-13 | Mọi enum có tag rõ (`type: bearer`), không dùng untagged → lỗi parse báo đúng chỗ. |

## 4. Định dạng file workspace (hợp đồng lâu dài nhất)

```
my-api/
  sendrook.yaml                 # format_version, id, name, settings, thứ tự collection
  collections/
    users-service/
      _collection.yaml          # auth, scripts, variables, order: [ids/tên con]
      auth/
        _folder.yaml            # auth, scripts, order
        login.req.yaml
      list-users.req.yaml
  environments/
    dev.env.yaml
    prod.env.yaml
  .sendrook/                    # LOCAL, tự thêm vào .gitignore
    local.yaml                  # env đang chọn, tab mở, biến override cá nhân
```

| ID | Luật |
|---|---|
| AR-20 | **1 request = 1 file `*.req.yaml`**, folder = thư mục + `_folder.yaml`. Thứ tự con lưu ở `order:` của file cha → kéo-thả chỉ đổi 1 file. |
| AR-21 | Tên file = slug của tên hiển thị; trùng thì thêm hậu tố `-2`. Đổi tên request = rename file (git hiểu là move). |
| AR-22 | Ghi file **deterministic**: thứ tự key cố định, LF, UTF-8, kết thúc bằng newline, string nhiều dòng dùng block `|`. Load → save không sửa gì = file không đổi một byte (có test round-trip). |
| AR-23 | Ghi **atomic**: ghi file tạm cùng thư mục → fsync → rename. Không bao giờ để file viết dở. |
| AR-24 | `sendrook.yaml` có `format_version: 1`. Bản mới đọc được mọi bản cũ qua migration tiến (forward-only); gặp version cao hơn mình → mở chỉ-đọc + cảnh báo, không ghi đè. |
| AR-25 | File watcher (`notify`): file đổi từ bên ngoài (git pull, sửa tay) → reload. Tab đang có thay đổi chưa lưu → hỏi giữ bản nào, không tự đè. |
| AR-26 | Body nhị phân/file upload lưu **đường dẫn tương đối** trong workspace, không nhúng base64 vào YAML. |

## 5. Pipeline gửi request (thứ tự cố định)

```mermaid
sequenceDiagram
  participant C as Caller (GUI/CLI/Runner)
  participant E as engine
  participant S as script
  participant T as template
  participant A as auth
  participant H as http
  participant St as storage
  C->>E: execute(request_id, env_id, cancel)
  E->>S: pre-request: collection → folder(s) → request
  E->>T: resolve {{vars}} (sau pre-script)
  E->>A: áp auth (theo Inherit), refresh token nếu hết hạn
  E->>St: lấy cookie theo domain
  E->>H: send(ResolvedRequest, cancel) → stream response
  H-->>E: Response + Timing + bản wire đã gửi
  E->>St: lưu cookie Set-Cookie
  E->>S: post-response: collection → folder(s) → request
  E->>St: ghi history (đã che secret)
  E-->>C: ExecutionResult { response, tests, console, warnings }
```

| ID | Luật |
|---|---|
| AR-30 | Thứ tự trên là **duy nhất** và dùng chung cho GUI, CLI, runner. Không đường gửi nào bỏ qua engine. |
| AR-31 | Ưu tiên biến (thấp → cao), theo Postman: **global < collection < environment < data (iteration) < local (script)**. Folder variables nằm giữa collection và environment. |
| AR-32 | Biến không định nghĩa: giữ nguyên `{{x}}` trong request + ghi warning vào kết quả. CLI có `--strict` biến warning thành lỗi. |
| AR-33 | Kết quả luôn kèm **bản wire request thực tế đã gửi** (URL đã resolve, header cuối cùng kể cả auth/cookie/Content-Length) để debug — giống Postman Console. |
| AR-34 | Mọi lần gửi huỷ được bằng `CancellationToken`; huỷ = drop kết nối ngay, kết quả trạng thái `Cancelled`, không ghi lỗi giả. |

## 6. Transport HTTP

| ID | Luật |
|---|---|
| AR-40 | Dựng trên **`hyper` 1.x + `hyper-util` + `tokio-rustls` + `hickory-resolver`**, KHÔNG dùng `reqwest`. Lý do: reqwest không cho đo riêng DNS/connect/TLS, tự đổi casing/thứ tự header và tự thêm header — API client cần kiểm soát wire chính xác. (Thay quyết định "reqwest" trước đó.) |
| AR-41 | Timing đo các mốc: `dns`, `connect`, `tls`, `ttfb`, `download`, `total` (đơn vị µs). Kết nối reuse → `dns/connect/tls = 0` + cờ `reused`. |
| AR-42 | Gửi header **đúng thứ tự và casing user nhập** (HTTP/1.1). Header tự động (User-Agent, Accept, Content-Length, Host) hiển thị trong editor dạng "auto", user tắt/ghi đè được. |
| AR-43 | Mặc định: verify TLS **bật**, follow redirect bật (max 10), timeout 0 = không giới hạn, tự giải nén gzip/br/deflate (body raw vẫn giữ). Tất cả ghi đè được ở workspace → collection → request. |
| AR-44 | Body response stream ra disk khi > 10 MB; GUI nhận preview (tối đa 2 MB) + đường dẫn file. Không bao giờ đẩy 50 MB qua IPC. |

## 7. Concurrency + runtime

| ID | Luật |
|---|---|
| AR-50 | `engine` sở hữu một `tokio` runtime multi-thread. API công khai của engine là `async`. |
| AR-51 | Script QuickJS không `Send` → chạy trên **thread pool riêng** (mỗi lần chạy 1 context mới, không giữ state giữa các request ngoài biến). Có timeout (mặc định 5s, qua interrupt handler) và memory limit (mặc định 64 MB). |
| AR-52 | Dữ liệu streaming (tiến độ download, message WebSocket/SSE/gRPC stream) đi qua `tokio::mpsc` → adapter chuyển thành Tauri event / dòng stdout. Không polling. |
| AR-53 | Workspace in-memory là **một nguồn sự thật** trong engine (`Arc<RwLock<..>>` hoặc actor); GUI chỉ gửi lệnh sửa (command), không giữ bản riêng rồi ghi đè. |

## 8. Hợp đồng IPC (GUI ↔ Rust)

| ID | Luật |
|---|---|
| AR-60 | Type TypeScript **sinh tự động** từ type Rust (`specta` + `tauri-specta`). Cấm viết tay interface TS trùng với struct Rust. CI fail nếu bindings đã sinh lệch với code. |
| AR-61 | Lệnh Tauri đặt tên `<domain>_<verb>` (`workspace_open`, `request_send`, `request_cancel`, `env_select`…). Mỗi lệnh là wrapper mỏng ≤ ~20 dòng gọi engine. |
| AR-62 | Lỗi qua IPC có dạng cố định `{ code: string, message: string, detail?: object }`; `code` ổn định (vd `http.timeout`, `workspace.parse`) để UI xử lý, `message` cho người đọc. |

## 9. Xử lý lỗi + log

| ID | Luật |
|---|---|
| AR-70 | Crate thư viện: lỗi bằng `thiserror`, enum riêng từng crate. `anyhow` chỉ được dùng trong `cli` và `app`. |
| AR-71 | Crate thư viện cấm `unwrap`/`expect`/`panic!` ngoài test (`clippy::unwrap_used`, `expect_used` = deny). Lỗi parse file chỉ rõ file + dòng + cột. |
| AR-72 | Log bằng `tracing`, ghi file local xoay vòng trong app-data. **Không telemetry.** Log không bao giờ chứa giá trị secret, header `Authorization`/`Cookie`, hay body (chỉ kích thước). |

## 10. Bảo mật

| ID | Luật |
|---|---|
| AR-80 | Biến `secret: true`: giá trị ở OS keychain (`keyring-core` + store từng OS: `apple-native-keyring-store`, `windows-native-keyring-store`, `zbus-secret-service-keyring-store`; service `sendrook`), key = `sendrook/<workspace_id>/<scope_id>/<var_key>` với `<scope_id>` = id environment \| id collection \| id folder \| `globals` (M3B D5 mở rộng `<env_id>` cho mọi scope); secret cấp máy theo host: `sendrook/app/client_cert/<host>`, `sendrook/app/proxy/<host>`; khoá API của trợ lý AI theo kind: `sendrook/app/ai/<provider>` (`gateway` \| `anthropic` \| `openai`; Ollama không có khoá) — đọc/ghi qua store của workspace đang mở, nên máy không có keychain OS thì khoá nằm trong `secrets.age` của từng workspace và ô khoá cần một workspace mở; token OAuth2: `sendrook/<workspace_id>/oauth2/<owner_id>/<env_id\|none>`; token truy cập của MCP server cục bộ: `sendrook/app/mcp_server/token`, chỉ ở store máy (không qua store của workspace). File YAML không bao giờ chứa giá trị (hàng secret ghi `value: ""`). Máy không có keychain → file mã hoá `.sendrook/secrets.age` (age, passphrase). Engine nhận store qua `SharedOptions.secret_store` (trait `SecretStore`), không bao giờ dùng default store toàn cục của `keyring-core`. Các port `SecretStore`, `HistoryStore`, `DataDirFs` nằm ở `storage`. Keychain theo từng OS và age fallback nằm ở crate `platform`. Engine không còn default secret store; app và cli tự dựng rồi truyền vào. |
| AR-81 | Script sandbox: không fs, không process, không network trực tiếp; mạng chỉ qua `pm.sendRequest` → đi qua engine (có cookie/proxy/verify TLS như request thường). |
| AR-82 | **Workspace trust**: lần đầu mở workspace có script (clone từ git, import file) → hỏi "tin workspace này?" trước khi chạy script. Chưa tin → gửi request được nhưng bỏ qua script, báo rõ. CLI cần cờ `--trust` hoặc workspace đã trust. |
| AR-85 | History lưu request đầy đủ + response body tối đa 1 MB (phần dư cắt, ghi cờ `truncated`), giữ 30 ngày hoặc 5.000 bản ghi (cái nào tới trước), cấu hình được trong settings. |
| AR-86 | **File tham chiếu từ workspace phải nằm trong root**: body file, multipart file, client cert đọc từ đường dẫn trong workspace → canonicalize (giải symlink) rồi kiểm tra nằm dưới root; ngoài root → lỗi `workspace.path_outside`, trừ khi user bật cho phép trong Settings (máy cục bộ, không ghi vào workspace). |
| AR-83 | History và export tự che giá trị secret và token auth (`***`). Export collection mặc định không kèm giá trị biến secret. (M4: export snippet và Postman còn che giá trị header/query nhạy cảm gõ tay — tên trong `sensitive::HEADERS`/`QUERY` — thành `***` + warning `export.credential_masked`; giữ nguyên hàng do Auth sinh và giá trị đã chứa `***` hoặc `{{…}}`. Che ở engine (`export_mask` cho snippet, `export_items` cho Postman), không ở UI hay importer.) |
| AR-84 | Tauri: bật CSP chặt, chỉ expose các command đã khai (capabilities allowlist), không bật `shell`/`fs` plugin rộng cho frontend. |

## 11. Tương thích bên ngoài

| ID | Luật |
|---|---|
| AR-90 | **Postman là chuẩn tương thích chính**: thứ tự ưu tiên biến, thứ tự script, API `pm.*`, collection v2.1 import/export. Insomnia/Bruno/Swagger 2.0 chỉ import; OpenAPI và HAR import + export collection (OpenAPI 3.0.3, HAR 1.2); cURL import + export request. (M4C sửa; bản gốc: "Insomnia/OpenAPI/cURL chỉ import (cURL cả export).") |
| AR-91 | Importer chỉ là hàm thuần `parse(bytes) -> Result<(Collection, Vec<ImportWarning>)>`. Không bỏ qua im lặng: gì không map được → warning có vị trí. (M4: dạng thực tế `sendrook_import::parse(format, bytes) -> Result<Imported, ImportError>`; `Imported` gom collections, environments, globals, examples, secrets, warnings; warning = `Diagnostic` có arg `location`, không có kiểu `ImportWarning` riêng.) (M4C: Bruno thư mục qua `bruno::parse_collection(&[(rel_path, bytes)])`, engine đọc thư mục; `parse_file(format, bytes, file_name)` cho định dạng cần tên file.) |
| AR-92 | Mỗi importer có golden test từ file export thật (Postman, Insomnia v4/v5, OpenAPI 3.0/3.1, cURL từ Chrome/Firefox "Copy as cURL"). M4C: Bruno (collection thật), HAR (Chrome + Firefox), Swagger 2.0 (petstore); mỗi thư mục fixture có `SOURCE.txt` ghi nguồn + license. |

## 12. Kiểm thử + verify-gate

| ID | Luật |
|---|---|
| AR-100 | Verify-gate mỗi task: `cargo fmt --check` · `cargo clippy --workspace --all-targets -- -D warnings` · `cargo test --workspace`; có frontend thì thêm `pnpm -C app/ui check` + `pnpm -C app/ui test`. |
| AR-101 | Test HTTP chạy với server local dựng trong test (axum/hyper), **không gọi internet**. TLS test dùng cert tự ký sinh bằng `rcgen`. |
| AR-102 | Định dạng file: test round-trip + property test (`proptest`): sinh model ngẫu nhiên → save → load → bằng nhau, và save lần 2 không đổi byte. |
| AR-103 | CI chạy macOS + Windows + Linux. Đường dẫn file luôn dùng `Path`, không nối chuỗi `/`. |

## 13. Ngân sách hiệu năng (đo trong CI/benchmark, vượt = bug)

| Chỉ số | Mục tiêu |
|---|---|
| Mở app nguội (macOS M1) | < 1 s tới khi gõ được |
| RAM khi rảnh, 1 workspace | < 150 MB |
| Load workspace 5.000 request | < 500 ms |
| Overhead engine so với curl (localhost) | < 2 ms |
| Response JSON 50 MB | hiển thị không đơ UI (viewer ảo hoá, preview) |
| Binary CLI | < 20 MB, tĩnh, không cần runtime |

## 14. Phiên bản + phát hành

| ID | Luật |
|---|---|
| AR-110 | App và CLI theo SemVer, chung số phiên bản. `format_version` của workspace đánh riêng, chỉ tăng khi đổi định dạng file không tương thích ngược. |
| AR-112 | License: **MIT OR Apache-2.0** cho mọi crate và app; dependency có license không tương thích (GPL/AGPL) bị chặn bằng `cargo deny` trong CI. |
| AR-111 | Commit theo Conventional Commits, tiếng Anh. CHANGELOG cập nhật mỗi thay đổi user thấy được. |

## 15. Đa ngôn ngữ (i18n) — thiết kế từ đầu

> Thêm 2026-11-15 theo yêu cầu user ("lưu ý thiết kế đa ngôn ngữ"). Ngôn ngữ v1: **Tiếng Việt + English**; kiến trúc phải thêm ngôn ngữ mới chỉ bằng cách thêm file dịch, không sửa code.

| ID | Luật |
|---|---|
| AR-120 | **Core không sinh câu chữ cho UI hiển thị nguyên văn.** Lỗi có `code()` ổn định (`<domain>.<kind>`, AR-62) + trường có cấu trúc; cảnh báo là `Diagnostic { code, args, message }` (`sendrook-model`). `message`/`Display` tiếng Anh chỉ là fallback cho CLI + log. UI dịch theo `code` + `args`. |
| AR-121 | **Một nguồn bản dịch: Project Fluent (`.ftl`)** ở `locales/<lang>/*.ftl` (vd `locales/vi/app.ftl`, `locales/en/errors.ftl`). Rust (CLI) dùng `fluent-bundle`; frontend dùng `@fluent/bundle` đọc **cùng file**. Fluent xử lý số nhiều, giống/giới, biến — không ghép chuỗi bằng tay. |
| AR-122 | Key dịch: mã lỗi/cảnh báo dùng nguyên `code` (`http-timeout` sau khi đổi `.`→`-` theo cú pháp Fluent); chuỗi UI dùng `<màn-hình>-<phần>-<ý>` (vd `sidebar-request-new`). Cấm chuỗi hiển thị viết cứng trong component Svelte/Rust (lint trong CI: không literal hiển thị ngoài file `.ftl`). |
| AR-123 | Thiếu bản dịch → rơi về `en`, rồi về `code`; không bao giờ hiện chuỗi rỗng. CI kiểm mọi key có ở `en` thì cũng có ở `vi` (báo key thiếu/thừa). |
| AR-124 | Ngôn ngữ mặc định theo locale hệ thống (`sys-locale`), đổi trong Settings, áp ngay không cần khởi động lại. CLI: theo `LANG`/`LC_ALL`, cờ `--lang`. Lựa chọn lưu ở settings người dùng (app-data), **không** lưu vào workspace (workspace dùng chung team đa ngôn ngữ). |
| AR-125 | Định dạng theo locale qua `Intl` (frontend): số, kích thước (KB/MB), thời gian, ngày giờ, thời lượng; sắp xếp/tìm kiếm tên trong sidebar dùng `Intl.Collator` (đúng thứ tự tiếng Việt có dấu) + tìm kiếm không phân biệt dấu ("dang nhap" khớp "Đăng nhập"). |
| AR-126 | Layout chịu được độ dài chữ thay đổi (tiếng Việt dài hơn tiếng Anh ~30%): không cố định chiều rộng nút/tab theo chữ, cắt chữ có tooltip; CSS dùng thuộc tính logic (`margin-inline-start`…) để sẵn sàng RTL; font mặc định hiển thị đủ dấu tiếng Việt + CJK. |
| AR-127 | **Dữ liệu người dùng không bị dịch**: tên request/collection, header, body, tên biến giữ nguyên ngôn ngữ người dùng nhập, hỗ trợ Unicode đầy đủ (tên file dùng slug ASCII — AR-21 — nhưng tên hiển thị giữ nguyên). |

## 16. Mở rộng: plugin, AI, mock, MCP server, git

> Thêm 2026-11-16 khi gom các tính năng v2 vào v1. Chi tiết chốt ở `/feature plan` của từng phase.

| ID | Luật |
|---|---|
| AR-130 | **Plugin chạy trong sandbox WASM** (`wasmtime`, WASI tối thiểu): không fs/process; quyền (mạng qua engine, đọc/ghi biến) khai báo trong manifest và user duyệt khi cài; plugin không chặn UI (timeout, memory limit như script — AR-51). |
| AR-131 | **AI là opt-in, không có backend Sendrook**: dùng API key của user (lưu keychain — AR-80) hoặc model local; tắt mặc định; chỉ gửi khi user bấm; hiện trước chính xác nội dung sẽ gửi; tự che secret (AR-83) trước khi gửi; không tự gửi request do AI sinh ra. |
| AR-132 | **Server cục bộ (mock, MCP server) mặc định chỉ bind `127.0.0.1`**; mở ra mạng ngoài phải bật rõ trong Settings và hiện cảnh báo. MCP server chỉ phục vụ workspace đã trust (AR-82) và xin phép trước mỗi lần gửi request thật. |
| AR-133 | **Git qua thư viện, không tự sửa file `.git` tay**: ưu tiên `gix` (pure Rust), rơi về git CLI của máy cho thao tác chưa hỗ trợ (push/credential); không lưu credential git trong app ngoài keychain. |
| AR-134 | **Load test và lịch chạy dùng chung engine** (AR-30) — không pipeline gửi thứ hai; load test có trần VU/RPS mặc định và cảnh báo khi đích không phải localhost. |
