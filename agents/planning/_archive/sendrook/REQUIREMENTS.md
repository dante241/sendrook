# REQUIREMENTS — Sendrook

> Ý ĐỊNH (làm gì + ranh giới), KHÔNG phải bản ghi đã-làm.
> Chỉ sửa khi ý định đổi (thêm/bỏ UC). "Đã code tới đâu" → ROADMAP + STATE, KHÔNG ở đây.
> UC-ID là khóa traceability: ROADMAP phase → M<x>-CONTEXT Requirement scope → AC → PLAN task → VERIFICATION. KHÔNG đổi UC-ID sau khi đã plan/code nếu không cập nhật toàn bộ trace.

**Nguồn yêu cầu:** chính file này (không có đặc tả ngoài). Bổ sung 2026-11-16: UC39–UC50 sau rà soát so với Postman/Insomnia 13/Bruno 4/Yaak 2026 (user chọn). Mô tả gốc của user (2026-11-15): "ứng dụng tương tự Postman & Insomnia, code bằng Rust".

## Đọc bắt buộc khi `/feature plan` một phase

**Chung cho mọi phase:** `ARCHITECTURE.md` (luật AR-xx — bắt buộc), `PROJECT.md` (Key Decisions mới nhất thắng), `ROADMAP.md` (dòng phase + Integration Contracts).

**M5A/M5B/M5C** (tách M5 2026-12-12, user chốt): `phases/M5A-scripts/research/{scout-engine,scout-ui}.md`; artboard `docs/design/sendrook-ui/screens/{ScriptsTests,WorkspaceTrust}.png` (M5A), `{Runner,RunnerDark}.png` (M5C).

**M8A/M8B** (tách M8 2026-12-14, auto): `phases/M8-protocols-extra/research/{scout,discuss}.md`; artboard `docs/design/sendrook-ui/screens/{Realtime,RealtimeDark,GraphQL,GraphQLDark}.png` (M8A); SOAP chưa có artboard (NEEDS-CONFIRM).

**M8B** (2026-12-14, auto): `phases/M8B-mqtt-soap/research/{scout-mqtt,scout-soap,scout-kinds-ui}.md` + `phases/M8-protocols-extra/research/discuss.md` §3–§4; artboard `docs/design/sendrook-ui/screens/{Realtime,RealtimeDark,GraphQL,GraphQLDark}.png` (hàng sidebar `MQTT Sensors`, `SOAP CurrencyConverter`); không artboard composer MQTT / editor SOAP (mở rộng artboard, NEEDS-CONFIRM).

**M11A/M11B** (tách M11 2026-12-15, auto): `phases/M11-extensibility/research/{scout-wasm,scout-ui,scout-integration}.md`; artboard `docs/design/sendrook-ui/screens/Extensions.png` (+ hộp Theme ở `Settings.png`), mask `phase: "M11"` của cặp `auth-types-light` (`tools/fidelity/screens.json`) thuộc M11B.

**M12A/M12B** (tách M12 2026-12-16, auto): `phases/M12-ai/research/{scout-ai,scout-mcp-server,scout-ui,discuss}.md`; artboard `docs/design/sendrook-ui/screens/Assistant.png`, `AssistantDark.png` (+ `source/Assistant.dc.html`); M12A làm UC57 + khung panel/Settings › Assistant, M12B làm UC61 (thẻ MCP trong panel + Settings, vùng che `phase: "M12B"` của cặp `assistant-light/-dark`). **Backlog ai-cloud-providers** (deferred, user 2026-12-16; từng là M12C rồi M12D): phần provider cloud của UC57 — Bedrock, Vertex AI, Azure AI Foundry, credential helper — theo https://claude.com/docs/third-party/claude-desktop/configuration; M12A làm gateway/anthropic/openai/ollama (M12A-CONTEXT D34). **M12C** (user 2026-12-16): phần agent của UC57 — hội thoại nhiều lượt có tool-use trong panel Assistant, dùng tool MCP server của M12B sau cổng trust + Allow/Deny mỗi lần gửi, preview/cho phép payload mỗi lượt (AR-131), lịch sử theo phiên panel; đọc thêm `phases/M12A-ai-assistant/M12A-CONTEXT.md` (Hợp đồng chung) và CONTEXT của M12B. Phase cloud cũ M12C đổi tên M12D rồi hoãn sang backlog (deferred, user 2026-12-16).

**M7A/M7B** (tách M7 2026-12-13, auto): `phases/M7-protocols/research/{scout-engine,scout-ui,scout-libs,discuss}.md`; artboard `docs/design/sendrook-ui/screens/{GraphQL,GraphQLDark,Realtime,RealtimeDark}.png` (M7A), `{Grpc,McpClient}.png` (M7B).

## v1 (làm ngay)

### Nền tảng + gửi request
| UC | Mô tả | Phase |
|----|-------|-------|
| UC1 | Tạo/mở workspace là 1 thư mục; collection, folder, request lưu dạng file YAML (1 request = 1 file), load/save round-trip không mất dữ liệu | M0 |
| UC2 | Gửi HTTP request: method bất kỳ, URL, query params, headers, body (none / raw JSON·XML·text / form-urlencoded / multipart file / binary) | M0 |
| UC3 | Nhận response: status, headers, body, size, tổng thời gian + breakdown DNS/connect/TLS/TTFB/download | M0 |
| UC4 | Cấu hình gửi: timeout, follow redirect (on/off, max), proxy HTTP/SOCKS, tắt verify SSL, client certificate, huỷ request đang chạy | M0 |
| UC5 | CLI `sendrook send <file.yaml>` in response (dùng để test core trước khi có GUI) | M0 |

### Giao diện desktop

> Mở rộng 2026-11-15 theo yêu cầu user ("tính năng ít vậy hả"). Tham chiếu: Postman, Insomnia, Bruno, Hoppscotch, Yaak, VS Code (tab/command palette). UC6–UC9 giữ ID, viết chi tiết hơn; UC26–UC37 là UC mới.

#### M1-desktop-core — dùng hằng ngày thay Postman
| UC | Mô tả | Phase |
|----|-------|-------|
| UC6 | **Sidebar collection**: cây collection/folder/request có màu theo method; tạo, đổi tên (inline), xoá (có undo), nhân bản, kéo-thả sắp xếp + chuyển folder, chọn nhiều để xoá/di chuyển; lọc theo tên/URL/method; thu gọn/mở tất cả; menu chuột phải (copy cURL, mở trong Finder/Explorer, copy đường dẫn file) | M1 |
| UC7 | **Editor request**: chọn method (gồm method tuỳ ý) + URL bar; dán lệnh cURL vào URL bar → tự chuyển thành request; bảng params ⇄ URL đồng bộ hai chiều; tự nhận path param `:id` thành bảng riêng; bảng key-value (headers, params, form) có bật/tắt từng dòng, cột mô tả, kéo-thả thứ tự, chế độ sửa hàng loạt dạng text; gợi ý tên header phổ biến + giá trị MIME; hiện header tự động (mờ) bật/tắt được | M1 |
| UC26 | **Editor body**: JSON/XML/text/HTML/JavaScript có highlight, kiểm lỗi cú pháp khi gõ, format/prettify, gấp khối; form-urlencoded + multipart có chọn file; binary chọn file (hiện tên + kích thước) | M1 |
| UC27 | **Setting từng request** trong tab riêng: timeout, redirect, verify SSL, proxy, client cert — hiện giá trị kế thừa từ folder/collection/workspace và nút "ghi đè" | M1 |
| UC8 | **Viewer response**: badge status/thời gian/kích thước có màu; body Pretty (JSON dạng cây gấp được + số dòng), Raw, Preview (HTML trong iframe sandbox, ảnh, PDF, audio/video), Hex cho nhị phân; tìm trong body (Cmd/Ctrl+F, regex); bật/tắt xuống dòng; copy body; lưu body ra file; tab Headers, Cookies; response lớn hiển thị không đơ (ảo hoá) | M1 |
| UC28 | **Tab "Đã gửi" + Timeline**: request thật đã gửi (URL đã resolve, toàn bộ header kể cả auto/auth/cookie), chuỗi redirect, thông tin TLS (version, cipher, chứng chỉ server: subject, issuer, hạn), biểu đồ thác nước DNS/connect/TLS/TTFB/download | M1 |
| UC29 | **Tab như VS Code**: tab xem trước (mở 1 click, bị thay khi click request khác; double-click/sửa → tab cố định), ghim tab, chấm báo chưa lưu, đóng tab khác/bên phải/tất cả, kéo đổi thứ tự, Cmd/Ctrl+1…9; mở lại app giữ nguyên tab, kích thước panel, env đang chọn | M1 |
| UC30 | **Layout**: panel request/response chia dọc hoặc ngang (đổi 1 phím), kéo thay đổi kích thước, ẩn/hiện sidebar; thanh trạng thái (workspace, env đang chọn, proxy đang bật) | M1 |
| UC9 | **Phím tắt + giao diện**: Cmd/Ctrl+Enter gửi, Cmd/Ctrl+S lưu, Cmd/Ctrl+N request mới, Cmd/Ctrl+W đóng tab, Cmd/Ctrl+L focus URL, Esc huỷ request; bảng xem toàn bộ phím tắt; theme sáng/tối/theo hệ thống; đổi font + cỡ chữ editor; zoom giao diện | M1 |
| UC31 | **Quản lý workspace**: mở thư mục, danh sách workspace gần đây, tạo workspace mới (trống hoặc mẫu có sẵn request demo), chuyển workspace; tự reload khi file đổi từ ngoài (git pull) và hỏi khi xung đột với tab chưa lưu (AR-25) | M1 |
| UC38 | **Đa ngôn ngữ (i18n) từ M1**: toàn bộ giao diện Tiếng Việt + English qua Fluent (`locales/*.ftl`, ARCHITECTURE §15); mặc định theo ngôn ngữ hệ thống, đổi trong Settings áp ngay; lỗi/cảnh báo dịch theo mã; số/kích thước/thời gian định dạng theo locale; tìm kiếm không phân biệt dấu; CLI theo `LANG`/`--lang` | M1 |
| UC67 | **Chặn file ngoài workspace**: đường dẫn file của body binary/multipart và client cert phải nằm trong thư mục workspace (sau khi giải symlink); ngoài root → lỗi `workspace.path_outside` trừ khi bật cho phép trong Settings (AR-86) | M1 |
| UC32 | **Màn hình Settings**: proxy toàn cục, chứng chỉ CA/client mặc định, timeout mặc định, giới hạn kích thước response hiển thị, theme/font, thư mục dữ liệu; thông báo lỗi dạng toast có mã lỗi và nút xem chi tiết | M1 (phần "thư mục dữ liệu" → M4B; đã hoãn khỏi M1, trước ghi M4 — tách phase 2026-12-08) |

#### M1B-macos-polish — cảm giác app macOS, design system dùng chung
| UC | Mô tả | Phase |
|----|-------|-------|
| UC68 | **Cảm giác app macOS**: title bar trong suốt, nút đèn giao thông nằm trong nội dung, kéo cửa sổ được từ vùng title; sidebar nền vibrancy (trong mờ như Finder/Notes); font hệ thống (`-apple-system`/SF Pro, 13px cho chrome); màu accent và focus ring theo cài đặt hệ thống; menu chuột phải là context menu native (sidebar, tab, bảng KV, viewer); phần khung app không bôi đen chữ được, con trỏ mặc định (không phải bàn tay) như app native; đổi light/dark mượt không nháy; chuyển động ≤ 200 ms và tắt khi bật Reduce Motion. Windows/Linux: không vibrancy thì dùng nền đặc, layout không vỡ | M1B |
| UC69 | **Design system + kiểm bằng mắt**: token màu/khoảng cách/typography/bo góc/bóng/chuyển động là CSS variable duy nhất, mọi màn hình M1 (sidebar, tab, URL bar, bảng KV, body editor, viewer, Đã gửi/Timeline, Settings, toast, hộp thoại) chỉ dùng token, không hard-code màu/px rời; CodeMirror theo cùng token; mỗi màn hình có ảnh chụp light + dark làm bằng chứng nghiệm thu; contrast chữ đạt WCAG AA | M1B |

#### M2-desktop-pro — năng suất cho người dùng nặng
| UC | Mô tả | Phase |
|----|-------|-------|
| UC33 | **Command palette** (Cmd/Ctrl+K): nhảy tới request bất kỳ theo tên/URL (fuzzy), chạy mọi lệnh (đổi env, đổi theme, tạo request…); **phím tắt tuỳ chỉnh** được, lưu trong settings | M2 |
| UC34 | **Lọc + so sánh response**: lọc JSON bằng JSONPath / jq ngay trong viewer; so sánh response hiện tại với lần gửi trước hoặc với một example (diff từng dòng); mở 2 request cạnh nhau | M2 |
| UC35 | **Example (response mẫu)**: lưu response thành example gắn với request (lưu file YAML cạnh request), xem lại, đặt tên; dùng làm tài liệu và làm nguồn cho mock server (v2) | M2 |
| UC36 | **Tài liệu**: mô tả Markdown cho collection/folder/request (sửa + xem trước); màn hình docs của collection liệt kê request + example | M2 |
| UC37 | **Console** toàn cục: log mọi request đã gửi trong phiên (request thật, response rút gọn, lỗi, log script), lọc, xoá, copy; **trợ năng**: dùng được toàn bộ bằng bàn phím, nhãn cho screen reader, contrast đạt WCAG AA | M2 |

### Environment, biến, auth
| UC | Mô tả | Phase |
|----|-------|-------|
| UC10 | Environment (dev/staging/prod) + biến global + biến collection; chọn env đang dùng; thứ tự ưu tiên rõ ràng | M3 |
| UC11 | Nội suy `{{var}}` ở URL/header/body/auth; biến động `{{$uuid}}`, `{{$timestamp}}`, `{{$randomInt}}`; highlight biến chưa định nghĩa trong editor | M3 |
| UC12 | Biến secret lưu OS keychain, không ghi giá trị vào file workspace | M3B |
| UC13 | Auth: No auth, Basic, Bearer, API Key (header/query), Digest, OAuth 2.0 (client credentials, authorization code + PKCE, refresh token); kế thừa auth từ folder/collection | M3B |
| UC14 | Cookie jar tự lưu/gửi cookie theo domain, xem/sửa/xoá cookie | M3B |
| UC39 | **Header kế thừa** ở collection/folder (như auth): header chung (vd `X-Tenant`, `Accept-Language`) khai 1 lần, request con tự nhận, ghi đè/tắt được ở cấp dưới; tab "Đã gửi" ghi rõ header đến từ cấp nào | M3 |
| UC40 | **Nối request không cần script**: biến/hàm template lấy giá trị từ response của request khác (`{{response("Login").body.token}}`, JSONPath/header/status); tuỳ chọn tự gửi lại request phụ thuộc khi chưa có hoặc đã cũ hơn N phút | M3 |
| UC41 | **Nguồn biến mở rộng**: file `.env` trong workspace (gitignore), biến môi trường hệ điều hành, biến "hỏi khi gửi" (prompt), CLI `--var k=v` / `--env-file` cho CI | M3 |
| UC42 | **Mạng doanh nghiệp**: dùng proxy hệ thống + PAC + danh sách NO_PROXY; CA bundle tuỳ chỉnh (thêm vào kho hệ thống); client certificate gán theo host/pattern ở Settings | M3B |
| UC43 | **Auth mở rộng**: AWS Signature v4, OAuth 2.0 device code + password grant, JWT tự ký (HS/RS/ES), OAuth 1.0a | M3B |
| UC44 | **Cảnh báo lộ secret**: phát hiện token/khoá dạng chữ thường trong header/body/URL (Bearer, AWS key, JWT…), gợi ý 1 click chuyển thành biến secret; cảnh báo lại khi export | M3B |

### History + Import/Export
| UC | Mô tả | Phase |
|----|-------|-------|
| UC15 | History mọi request đã gửi (request + response rút gọn), tìm kiếm, mở lại, lưu vào collection | M4B |
| UC16 | Import collection Postman v2.1, Insomnia export (v4/v5), OpenAPI 3.x (sinh request từ path), cURL | M4 |
| UC17 | Export request thành cURL + code snippet (Rust reqwest, JS fetch, Python requests, Go net/http); export collection sang Postman v2.1 | M4 |
| UC45 | **Import/export mở rộng**: import Bruno (`.bru`), HAR, Swagger 2.0, environment/globals Postman; export HAR và OpenAPI 3 từ collection; import hàng loạt bằng kéo-thả thư mục | M4 (env/globals Postman), M4C (còn lại) |
| UC46 | **Lịch sử theo request + tìm toàn văn**: mỗi request giữ N response gần nhất (xem lại, so sánh); tìm kiếm toàn văn trong URL/header/body của cả workspace, nhảy tới kết quả | M4B |

### Script, test, runner
| UC | Mô tả | Phase |
|----|-------|-------|
| UC18 | Pre-request script + post-response script JS ở cấp request/folder/collection; API tập con `pm.*` (`pm.environment`, `pm.variables`, `pm.request`, `pm.response`, `pm.test`, `pm.expect`, `pm.sendRequest`) để chạy script Postman cũ | M5A |
| UC19 | Kết quả test hiển thị pass/fail từng assertion + console log của script | M5A |
| UC20 | Collection runner trong GUI: chạy cả collection/folder theo thứ tự, iterations, file dữ liệu CSV/JSON, delay | M5B (engine), M5C (GUI) |
| UC21 | CLI `sendrook run <workspace> --env <name>` (thay Newman), exit code ≠ 0 khi test fail, report JUnit XML + JSON | M5B |
| UC47 | **Kiểm tra không cần code**: bảng assertion (status, header, thời gian, JSONPath so sánh `== != > < contains matches`), validate response theo JSON Schema hoặc OpenAPI của collection; chạy được trong runner + CLI | M5C |
| UC48 | **Workspace trust**: lần đầu mở workspace có script (clone/import) hỏi tin hay không (AR-82); chưa tin → gửi được nhưng bỏ qua script; CLI `--trust` | M5A (GUI + engine), M5B (CLI `--trust`) |
| UC49 | **CLI cho script/AI agent**: `sendrook send/run --format json` xuất kết quả có cấu trúc (status, header, body, timing, test, mã lỗi) ổn định để parse | M5B |

### Giao thức nâng cao
| UC | Mô tả | Phase |
|----|-------|-------|
| UC22 | GraphQL: editor query + variables, introspection schema, autocomplete + docs explorer | M7A |
| UC23 | WebSocket + Server-Sent Events: kết nối, gửi/nhận message, log có timestamp | M7A |
| UC24 | gRPC: nạp `.proto` hoặc server reflection, gọi unary + streaming (tonic + prost-reflect) | M7B |
| UC50 | **MCP client**: kết nối MCP server (stdio / Streamable HTTP), liệt kê và gọi tool/resource/prompt, xem log JSON-RPC; lưu như một loại request trong collection | M7B |

### Phân phối
| UC | Mô tả | Phase |
|----|-------|-------|
| UC25 | Đóng gói macOS (dmg, ký + notarize), Windows (msi), Linux (AppImage/deb); auto-update; binary CLI riêng qua GitHub Releases / Homebrew / cargo install | M13 |
| UC70 | **Website giới thiệu sản phẩm** (sendrook.dev): trang chủ (Sendrook là gì, tính năng chính, ảnh app thật), trang tải về (GitHub Releases, Homebrew, cargo install, yêu cầu hệ điều hành), tài liệu (bắt đầu nhanh, CLI, định dạng collection); tiếng Anh + tiếng Việt; site tĩnh, không tracking; tách khỏi app (user chốt 2026-12-21) | M14 |

### Mở rộng (gom từ v2 — user chốt 2026-11-16 "gom v2 lên luôn, làm 1 lần")
| UC | Mô tả | Phase |
|----|-------|-------|
| UC51 | **Mock server local**: dựng server giả từ example (UC35) hoặc OpenAPI; khớp method + path + query/header; độ trễ/lỗi giả lập; bind `127.0.0.1` mặc định; bật/tắt từ app và `sendrook mock` | M9B |
| UC52 | **Load test nhẹ**: chạy 1 request/collection với N virtual user, RPS mục tiêu, thời lượng; biểu đồ latency p50/p95/p99, throughput, tỉ lệ lỗi; xuất kết quả JSON | M6A (engine + CLI), M6B (GUI) |
| UC53 | **Git ngay trong app**: xem thay đổi, stage, commit, pull, push, chọn nhánh cho thư mục workspace (dùng git của máy / `gix`); giải quyết xung đột file YAML từng request | M10 |
| UC54 | **Thiết kế OpenAPI**: editor OpenAPI 3.x có lint (quy tắc kiểu Spectral), xem trước tài liệu, sinh collection từ spec và đồng bộ khi spec đổi | M9A |
| UC55 | **Giao thức thêm**: MQTT (pub/sub, QoS, retained), Socket.IO (emit/on, namespace), SOAP/WSDL (nạp WSDL, sinh envelope) | M8A (Socket.IO), M8B (MQTT, SOAP/WSDL) |
| UC56 | **Plugin WASM**: plugin auth/template-function/importer/theme chạy trong sandbox WASM (wasmtime), quyền khai báo trước (mạng/biến), cài từ file hoặc thư mục | M11B |
| UC57 | **Trợ lý AI**: sinh request/test/assertion từ mô tả hoặc từ response, giải thích lỗi; dùng API key của user (OpenAI/Anthropic/…) hoặc model local (Ollama); tắt mặc định, chỉ gửi dữ liệu khi user bấm, hiện trước nội dung sẽ gửi | M12A (gateway/Anthropic/OpenAI-compatible/Ollama, một lượt); M12C (agent nhiều lượt có tool-use qua tool MCP của M12B); backlog (deferred, user 2026-12-16): Bedrock, Vertex AI, Azure AI Foundry, credential helper |
| UC58 | **Nhiều cửa sổ**: mở workspace/request ở cửa sổ riêng, kéo tab ra cửa sổ mới | M2 |
| UC59 | **Trạng thái git trên sidebar**: đánh dấu request/folder mới, đã sửa, chưa commit, xung đột | M10 |
| UC60 | **Theme tuỳ biến**: file theme (màu, font) cài/chia sẻ được; theme qua plugin (UC56) | M11A (file theme) · M11B (theme qua plugin) |
| UC61 | **MCP server**: Sendrook chạy như MCP server cục bộ cho AI assistant (liệt kê collection, đọc request, gửi request trong workspace đã trust), chỉ lắng nghe local, xin phép trước khi gửi | M12B |
| UC62 | **Report HTML + GitHub Action**: runner/CLI xuất report HTML tự chứa; GitHub Action chính thức chạy `sendrook run` và đăng kết quả | M6A |
| UC63 | **Chạy theo lịch (monitor local)**: lên lịch chạy collection định kỳ khi app mở (hoặc qua `sendrook run` + cron), thông báo khi fail, lưu lịch sử chạy | M6B |
| UC64 | **Template request / snippet**: lưu request mẫu và đoạn body/header tái sử dụng, chèn nhanh khi tạo request | M11A |
| UC65 | **GraphQL subscription** qua WebSocket (graphql-ws / subscriptions-transport-ws) | M8A |
| UC66 | **Code snippet thêm ngôn ngữ**: HTTPie, wget, PHP, Java, C#, Swift, Kotlin | M4 |

## v2 (sau — không làm milestone này)

- (mọi mục v2 cũ đã gom vào v1 ngày 2026-11-16)
- **UC57 › provider AI trên cloud** (Amazon Bedrock bearer/SigV4, Google Vertex AI OAuth, Azure AI Foundry, credential helper script) — deferred, user 2026-12-16 (từng là phase M12C → M12D): chưa cần; M12A có kind `gateway` để đi qua gateway tự host. Lý do + hợp đồng giữ ở ROADMAP (Backlog + contract deferred) và M12A-CONTEXT D34.

## Out-of-scope (KHÔNG làm — ranh giới cứng)

> Agent KHÔNG tự ý làm các mục dưới. Vượt ranh giới = dừng, hỏi user.

- Tài khoản người dùng, cloud sync, server backend của Sendrook.
- Telemetry/analytics bật mặc định.
- Bản web/mobile.
- Marketplace / thanh toán.
