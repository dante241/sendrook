# Sendrook — UI handoff (bản để code)

Ngày xuất: 2026-12-09 · Nguồn: canvas thiết kế "API Client macOS" · Phong cách: macOS 26 (Tahoe)

Tài liệu này trả lời câu hỏi "dùng gì để code UI và code theo cái gì". Nó đi cùng `ARCHITECTURE.md`, `REQUIREMENTS.md` của dự án và không thay thế chúng. Chỗ nào tài liệu này mâu thuẫn với `ARCHITECTURE.md` thì `ARCHITECTURE.md` thắng.

## 1. Trong gói này có gì

| Thư mục | Nội dung | Dùng để |
|---|---|---|
| `screens/` | 59 ảnh PNG, mỗi artboard một ảnh, rộng 1440 px (cao 900 px, riêng trang Design System cao hơn) | Đối chiếu bằng mắt, làm ảnh nghiệm thu UC69 |
| `tokens/mac.css` | Toàn bộ token và style của mọi control, component | Chép token và CSS vào app |
| `tokens/tokens.json` | Token dạng JSON: `light`, `dark` (đã gộp), `darkOverrides` | Sinh theme CodeMirror, kiểm tra tự động |
| `source/*.dc.html` | Markup nguồn của từng màn hình + `canvas.json` | Tra cấu trúc DOM, class, nội dung mẫu |

Lưu ý về ảnh: ảnh được chụp trong môi trường không tải được font web và không có SF Pro, nên chữ trong ảnh là font dự phòng. Trên máy Mac thật chữ sẽ là SF Pro / SF Mono. Bố cục, khoảng cách và màu thì đúng.

Lưu ý về `source/`: các file `.dc.html` chạy bằng runtime riêng của công cụ thiết kế, mở trực tiếp bằng trình duyệt sẽ không hiển thị. Hãy đọc chúng như bản mẫu markup. Cú pháp tương ứng sang Svelte:

| Trong `.dc.html` | Trong Svelte 5 |
|---|---|
| `{{ x }}` | `{x}` |
| `<sc-if value="{{ a }}">` | `{#if a}` |
| `<sc-for list="{{ xs }}" as="x">` | `{#each xs as x}` |
| `<dc-import name="Main" req-tab="auth">` | `<Workspace reqTab="auth" />` |
| `onClick="{{ f }}"` | `onclick={f}` |
| `renderVals()` trong `<script>` | `$state` / `$derived` trong component |

Dữ liệu trong `renderVals()` là dữ liệu mẫu để dựng hình. Theo AR-04, frontend thật không chứa nghiệp vụ: mọi dữ liệu lấy qua lệnh Tauri.

## 2. Chọn gì để code

Các lựa chọn dưới đây bám theo `ARCHITECTURE.md` (Tauri + Svelte 5 + TypeScript sinh từ Rust, Fluent cho i18n). Phần mình bổ sung là riêng cho tầng giao diện.

| Hạng mục | Chọn | Lý do |
|---|---|---|
| Khung app | Tauri 2, frontend ở `app/ui` | Theo ARCHITECTURE §1 |
| UI framework | Svelte 5 (runes) + TypeScript | Theo ARCHITECTURE; type sinh bằng `tauri-specta` (AR-60) |
| CSS | CSS thuần + CSS variable, lấy từ `tokens/mac.css` | UC69 yêu cầu token là CSS variable duy nhất. Không dùng Tailwind, không dùng thư viện component có sẵn (Material, shadcn…): chúng mang style riêng và sẽ lệch khỏi macOS |
| Component | Tự viết bộ `lib/ui/*` mỏng, bọc đúng các class trong `mac.css` (xem mục 4) | Số control ít, style đã có sẵn |
| Editor code | CodeMirror 6, theme sinh từ token `--c-*`, `--bg`, `--fg`, `--find` | UC69: CodeMirror theo cùng token |
| Icon | Lucide (`lucide-svelte`), stroke 1.75, bo tròn đầu nét | Mã nguồn mở, dùng được trên cả macOS, Windows, Linux. Bảng tên ở trang Design System và mục 6 |
| i18n | `@fluent/bundle`, đọc `locales/<lang>/*.ftl` | AR-121. Không viết cứng chuỗi trong component (AR-122) |
| Danh sách dài | Ảo hoá (virtual list) cho sidebar, history, console, bảng message | Workspace lớn, history 5.000 bản ghi |
| Menu bar, menu chuột phải | Menu native của Tauri, không dựng bằng HTML | UC68. Artboard `NativeMenus` chỉ minh hoạ nội dung menu |
| Cửa sổ | `titleBarStyle: overlay`, đèn giao thông nằm trong sidebar; vibrancy cho sidebar trên macOS | UC68 |

Ba điểm cần biết trước khi code:

1. **SF Symbols không dùng được.** Ở các lượt trao đổi trước mình có nói dev gọi SF Symbols theo tên; điều đó chỉ đúng với app AppKit/SwiftUI. Sendrook là webview và còn chạy trên Windows/Linux, nên không đóng gói SF Symbols được. Vì vậy chọn Lucide và chỉnh nét cho gần SF Symbols. Icon vẽ trong artboard là hình thay thế, khi code lấy icon Lucide theo bảng tên.
2. **"Liquid Glass" là mô phỏng.** Webview không có vật liệu kính thật của macOS 26. Thiết kế dùng `backdrop-filter: saturate(180%) blur(20px)` cộng nền bán trong suốt (token `--glass`, `--bg-sidebar`). Riêng sidebar có thể bật vibrancy thật của cửa sổ qua Tauri; phần còn lại giữ CSS. Mức hỗ trợ cụ thể của Tauri cho hiệu ứng cửa sổ trên macOS 26 mình chưa kiểm chứng, cần thử khi dựng khung.
3. **Windows/Linux:** không có vibrancy thì dùng nền đặc (`--bg-2` cho sidebar), bố cục giữ nguyên (UC68). Thiết kế hiện chỉ vẽ cho macOS.

## 3. Token

Mọi màu, khoảng cách, bo góc, bóng, chuyển động đều là biến CSS khai báo trên `.mac` (sáng) và `.mac.dark` (tối). Component chỉ được dùng biến, không viết màu hay px rời. Bảng dưới là các token chính; đầy đủ ở `tokens/tokens.json` (146 token, bản tối ghi đè 73).

**Nền và chữ**

| Token | Sáng | Tối |
|---|---|---|
| `--bg` | `#FFFFFF` | `#1E1E20` |
| `--bg-2` | `#F5F5F7` | `#2A2A2D` |
| `--bg-3` | `#EDEDF0` | `#333336` |
| `--bg-sheet` | `#F4F4F6` | `#2C2C2E` |
| `--bg-sidebar` | `rgba(242,242,245,.78)` | `rgba(44,44,48,.70)` |
| `--card` | `rgba(0,0,0,.035)` | `rgba(255,255,255,.055)` |
| `--fg` | `#1D1D1F` | `#F2F2F7` |
| `--fg-2` | `#5F5F66` | `#ABABB2` |
| `--fg-3` | `#6E6E73` | `#98989F` |
| `--fg-ph` | `#76767B` | `#8A8A90` |
| `--sep` | `rgba(0,0,0,.10)` | `rgba(255,255,255,.12)` |
| `--fill-1` | `rgba(0,0,0,.04)` | `rgba(255,255,255,.05)` |
| `--fill-2` | `rgba(0,0,0,.07)` | `rgba(255,255,255,.09)` |

**Accent và trạng thái**

| Token | Sáng | Tối |
|---|---|---|
| `--accent` | `#0A64D6` | `#2472E0` |
| `--accent-soft` | `rgba(10,100,214,.10)` | `rgba(60,140,255,.16)` |
| `--focus` | `rgba(10,100,214,.38)` | `rgba(60,140,255,.5)` |
| `--ok` | `#1E7B38` | `#4CC46A` |
| `--warn` | `#94540A` | `#F0AE45` |
| `--err` | `#C4271A` | `#FF6B5F` |
| `--env-green` | `#2E9E4F` | `#3DBE5F` |
| `--env-amber` | `#D9890B` | `#F0A43A` |
| `--env-red` | `#D73A30` | `#FF6159` |

**Màu method và code**

| Token | Sáng | Tối |
|---|---|---|
| `--m-get` | `#0B7A75` | `#3FC7BF` |
| `--m-post` | `#9A5B00` | `#F0AE45` |
| `--m-put` | `#3D4FC4` | `#8C9BFF` |
| `--m-patch` | `#8B3FB4` | `#C79BFF` |
| `--m-del` | `#B4233C` | `#FF7A85` |
| `--m-gql` | `#B0307E` | `#F07AC0` |
| `--m-stream` | `#0B6E99` | `#5CC2F0` |
| `--var-fg` | `#0858BE` | `#8CB8FF` |
| `--c-key` | `#7A3E9D` | `#C79BFF` |
| `--c-str` | `#1E6E4E` | `#7BD6A8` |
| `--c-num` | `#2B57C6` | `#8CB4FF` |
| `--c-kw` | `#B0307E` | `#F07AC0` |
| `--find` | `#FFE066` | `#8A6D00` |

**Kích thước (giống nhau ở sáng và tối)**

| Nhóm | Giá trị |
|---|---|
| Khoảng cách | `--s1` 4 · `--s2` 8 · `--s3` 12 · `--s4` 16 · `--s5` 20 · `--s6` 24 · `--s8` 32 |
| Chiều cao control | `--h-sm` 20 · `--h-md` 24 · `--h-lg` 28 · `--h-xl` 34 |
| Bo góc | field `--r-md` 8 · dòng `--r-row` 8 · card/sidebar/menu `--r-card` 12 · cửa sổ `--r-win` 18 · sheet 22 · alert 24 · nút/menu chọn/segment: viên tròn (`--r-pill`) |
| Thanh | toolbar 44 · hàng tab request đang mở 34 · hàng tab mục 36 · thanh phụ 32 · status bar 28 |
| Dòng | sidebar 30 · bảng 26 · menu 24 · dòng trong card 44 |
| Sidebar | rộng 240, nổi cách mép cửa sổ 7 px, bo 12 |
| Chuyển động | `--fast` 150ms · `--normal` 250ms · `--ease` · tắt hết khi Reduce Motion |
| Font | `--font` (SF Pro, 13 px cho khung app) · `--mono` (SF Mono, 12–12.5 px cho URL, header, code) |

Màu accent hiện cố định xanh. UC68 yêu cầu theo màu accent hệ thống: khi code, gán `--accent` từ giá trị hệ thống lúc khởi động và giữ xanh làm mặc định. Thiết kế chưa vẽ các màu accent khác.

## 4. Component cần viết

Mỗi dòng là một component Svelte bọc một class trong `mac.css`. Trạng thái và kích cỡ xem ở artboard `DSControls`, `DSComponents`.

| Component | Class | Ghi chú |
|---|---|---|
| `Button` | `.btn` + `.def` (chính), `.danger`, `.plain`, `.sm`, `.lg`, `.xl`, `.icon` | Mỗi vùng chỉ một nút chính, đặt bên phải |
| `PopUp` (menu chọn) | `.pop` (+ `.plain`, `.sm`, `.lg`) chứa `<select>` thật phủ lên | Dùng `<select>` gốc để có menu native và bàn phím |
| `TextField` | `.input`, `.field`, `.help` (+ `.err`, `.lg`) | |
| `TokenField` | `.fld` + chip `.var` / `.var.bad` | Ô URL, giá trị header có biến `{{x}}`. Thực chất là CodeMirror một dòng |
| `SearchField` | `.search` (+ `.cnt`, `.clear`) | |
| `Checkbox`, `Radio` | `input[type=checkbox]`, `input[type=radio]`, nhãn `.check` | Có trạng thái `.mixed` |
| `Switch` | `input.switch` | Cho thiết lập có hiệu lực ngay |
| `Segmented` | `.seg` (+ `.nav`) | Chỉ để đổi cách xem cùng một thứ |
| `SectionTabs` | `.tabsbar` + `.utabs` | Tab mục một tầng (Params, Body…). Không lồng tầng tab thứ hai |
| `RequestTabs` | `.tabs`, `.tab`, `.tab-add` | Tab request đang mở; nghiêng = xem trước, chấm = chưa lưu, ghim |
| `Toolbar` | `.tbar`, `.title`, `.glass-grp`, `.tb` | |
| `Sidebar` | `.side`, `.side-top`, `.side-head`, `.sec`, `.row` (+ `.on`, `.multi`, `.ind1/2`, `.dragging`, `.drop-before`) | |
| `WorkspaceSwitcher` | `.ws-btn`, `.ws-ico`, `.ws-menu` | |
| `MethodBadge` | `.meth` + `.m-get`… | |
| `IconTile` | `.tile` (+ màu) | |
| `Table` | `.tbl` (+ `tr.on`, `td.cc`) | Bảng key-value sửa tại chỗ |
| `Card`, `FormRow` | `.box`, `.frow`, `.l` | Kiểu Settings |
| `CodeView` | `.code`, `.cl`, `.no` | Chỉ là hình minh hoạ; code thật dùng CodeMirror |
| `StatusPill`, `Tag`, `Kbd` | `.st`, `.rstat`, `.tag`, `.kbd` | |
| `Sheet`, `Alert` | `.sheet` (+ head/body/foot), `.alert`, `.dim-win` | Sheet trượt từ trên; alert giữa cửa sổ |
| `Menu` | `.menu`, `.mi`, `.msep` | Chỉ cho popover trong nội dung (gợi ý header, autocomplete). Menu chuột phải dùng native |
| `StatusMessage` | `.toast.statusmsg` | Thông báo ngắn kèm Undo, nằm trong status bar |
| `ErrorCard` | xem `ErrorToast` | Lỗi cần đọc: thẻ góc dưới phải |
| `FloatPanel` | `.float-panel` | Panel Assistant |
| `Empty` | `.empty`, `.side-empty` | |

## 5. Quy tắc hành vi đã chốt

Đây là các quyết định trong quá trình thiết kế. Code theo đúng để không phải bàn lại.

- **Bố cục cửa sổ chính:** sidebar trái (chọn workspace → ô Filter → bộ chuyển Collections · Environments · History → cây collection → thanh Git), bên phải là toolbar, hàng tab request đang mở, dòng URL, hai khung request / response, status bar.
- **Khung request và response cùng cấu trúc:** một hàng tab mục căn trái; lựa chọn phụ là menu chọn nhỏ ở thanh phụ (kiểu body, kiểu xem, loại script). Không có tầng tab thứ hai.
- **Trạng thái response** (`200 OK · ms · KB`) nằm cuối hàng tab của khung response. Khi khung hẹp dưới 640 px thì ẩn dung lượng.
- **Hai khung** xếp cạnh nhau hoặc chồng, đổi bằng ⌥⌘L.
- **Environment** chọn ở status bar (⌃E). Production: nút nền đỏ nhạt, chữ đỏ.
- **Chọn trong sidebar:** chỉ request đang mở được tô accent, chữ trắng. Các request chọn thêm bằng ⌘/⇧-click tô accent nhạt, dòng liền nhau gộp thành một khối. Cửa sổ không active thì dòng chọn chuyển xám.
- **Filter sidebar:** lọc theo tên, URL, method; không phân biệt dấu tiếng Việt; folder không khớp thì ẩn, folder khớp tự mở; tô vàng phần khớp; hiện số kết quả; có trạng thái rỗng.
- **Workspace:** đổi qua menu ở đầu sidebar; tạo mới bằng sheet `NewWorkspace`; quản lý ở cửa sổ `WorkspaceSettings`.
- **Settings** kiểu System Settings: sidebar mục bên trái, card bên phải, thay đổi có hiệu lực ngay, không có nút Lưu.
- **Thông báo:** việc nhỏ hoàn tác được → dòng trong status bar kèm Undo; lỗi → thẻ góc dưới phải, có mã lỗi; việc cần quyết định → alert hoặc sheet.
- **Xoá:** chuyển vào Trash kèm Undo, không hỏi trước. Chỉ hỏi với việc không hoàn tác được.
- **Secret:** không bao giờ hiện giá trị; cảnh báo khi phát hiện khoá viết thẳng trong header/body.
- **Bàn phím:** mọi control tới được bằng Tab, vòng focus 3 px màu `--focus`. Phím tắt ở artboard `ShortcutSheet`.
- **Chữ dài (tiếng Việt):** không cố định chiều rộng nút hay tab theo chữ; cắt chữ có tooltip (AR-126).

## 6. Icon (Lucide)

| Chỗ dùng | Tên Lucide |
|---|---|
| Tìm / ⌘K | `search` |
| Code snippet | `code-xml` |
| Assistant | `sparkles` |
| Inspector | `panel-right` |
| Ẩn/hiện sidebar | `panel-left` |
| Copy | `copy` |
| Lưu ra file | `arrow-down-to-line` |
| Lưu example | `bookmark` |
| So sánh | `arrow-left-right` |
| Chia sẻ | `share` |
| Folder | `folder` |
| Nhánh Git | `git-branch` |
| Ghim tab | `pin` |
| Trust | `shield-check` |
| Chạy | `play` |
| Cảnh báo | `triangle-alert` |

Tên lấy theo bộ Lucide mình biết; kiểm tra lại với phiên bản `lucide-svelte` cài thực tế. Quy ước nét: 1.75 cho icon 15–18 px, 2.3 cho icon dưới 13 px, 2 cho icon trong ô màu.

## 7. Danh sách màn hình

Ảnh: `screens/<Tên>.png`. Markup: `source/<Tên>.dc.html`. Cột "Component" là tên gợi ý, bạn đổi được.

| Nhóm | Artboard | Nội dung và UC | Component gợi ý |
|---|---|---|---|
| Soạn & gửi | `Main` | Request editor — UC6–9, 26–30, 39, 44 | routes/Workspace.svelte (RequestEditor + ResponseViewer) |
| Soạn & gửi | `MainVi` | Tiếng Việt — UC38, AR-126 | = Main, locale vi |
| Soạn & gửi | `MainDark` | Dark + OAuth 2.0 + Production env — UC13, UC69 | = Main, theme dark, env=prod |
| Soạn & gửi | `AuthTypes` | Auth types & grants — UC13, UC43 | request/AuthTab.svelte |
| Soạn & gửi | `EditorDetails` | Header suggestions, find, cURL paste — UC7, UC8 | request/HeadersTab.svelte, response/FindBar.svelte |
| Soạn & gửi | `SidebarOps` | Multi-select, undo, multipart — UC6, UC26 | sidebar/CollectionTree.svelte (multi-select) |
| Soạn & gửi | `WorkspaceSwitch` | Workspace switcher — recent, open, clone | sidebar/WorkspaceSwitcher.svelte |
| Soạn & gửi | `SidebarFilter` | Sidebar filter — matches, highlight, empty state | sidebar/Filter.svelte |
| Soạn & gửi | `ErrorToast` | Error toast, stacked panes — UC30, UC32, UC67 | request/SettingsTab.svelte, shell/ErrorCard.svelte |
| Soạn & gửi | `PromptVars` | Ask when sending — UC41 | dialogs/PromptVars.svelte |
| Soạn & gửi | `NativeMenus` | Native menus — UC68 | menu native của Tauri (không phải HTML) |
| Soạn & gửi | `EmptyState` | Empty state — first run | response/Empty.svelte |
| Soạn & gửi | `Onboarding` | Onboarding — teach ⌘↵ by doing | dialogs/Onboarding.svelte |
| Soạn & gửi | `ShortcutSheet` | Keyboard shortcuts ⌘/ — UC9 | dialogs/Shortcuts.svelte |
| Soạn & gửi | `DragDrop` | Drag to reorder, drop file to import — UC6, UC45 | sidebar/CollectionTree.svelte (dnd), shell/DropOverlay.svelte |
| Workspace & ứng dụng | `Welcome` | Welcome — UC31 | windows/Welcome.svelte |
| Workspace & ứng dụng | `NewWorkspace` | New workspace — UC31 | dialogs/NewWorkspace.svelte |
| Workspace & ứng dụng | `WorkspaceSettings` | Manage workspaces — UC31, UC27, UC48 | windows/Workspaces.svelte |
| Workspace & ứng dụng | `Environments` | Environments & variables — UC10–12, 41 | routes/Environments.svelte |
| Workspace & ứng dụng | `Settings` | Settings — UC9, 32, 38, 42, 67 | windows/Settings.svelte |
| Workspace & ứng dụng | `Cookies` | Cookies — UC14 | dialogs/Cookies.svelte |
| Workspace & ứng dụng | `FileConflict` | File changed on disk — UC31, AR-25 | dialogs/FileConflict.svelte |
| Workspace & ứng dụng | `MultiWindow` | Multiple windows — UC58, UC34 | cửa sổ Tauri thứ hai, cùng Workspace.svelte |
| Workspace & ứng dụng | `UpdateAbout` | Update & notification — UC25, UC63 | dialogs/Update.svelte + notification hệ thống |
| Dữ liệu | `CommandPalette` | Command palette — UC33 | shell/CommandPalette.svelte |
| Dữ liệu | `Import` | Import — UC16, 45 | dialogs/Import.svelte |
| Dữ liệu | `CodeSnippet` | Code snippet — UC17, 66 | dialogs/CodeSnippet.svelte |
| Dữ liệu | `History` | History & compare — UC15, 34, 46 | routes/History.svelte |
| Dữ liệu | `Docs` | Examples & docs — UC35, 36 | routes/Docs.svelte |
| Script & tự động | `WorkspaceTrust` | Workspace trust — UC48 | dialogs/Trust.svelte |
| Script & tự động | `ScriptsTests` | Scripts, assertions, console — UC18, 19, 37, 47 | request/ScriptsTab.svelte, response/TestsTab.svelte, shell/Console.svelte |
| Script & tự động | `Runner` | Collection runner — UC20, 21, 49 | windows/Runner.svelte |
| Script & tự động | `LoadTest` | Load test & monitors — UC52, 62, 63 | routes/LoadTest.svelte |
| Giao thức | `GraphQL` | GraphQL — UC22, 65 | protocols/GraphQL.svelte |
| Giao thức | `Realtime` | WebSocket · SSE · MQTT · Socket.IO — UC23, 55 | protocols/Realtime.svelte |
| Giao thức | `Grpc` | gRPC — UC24 | protocols/Grpc.svelte |
| Giao thức | `McpClient` | MCP client — UC50 | protocols/Mcp.svelte |
| Nền tảng | `ApiDesign` | OpenAPI design + mock — UC51, 54 | routes/ApiDesign.svelte |
| Nền tảng | `Git` | Git — UC53, 59 | routes/Git.svelte |
| Nền tảng | `Extensions` | Plugins, themes, templates — UC56, 60, 64 | routes/Extensions.svelte |
| Nền tảng | `Assistant` | AI assistant + MCP server — UC57, 61 | shell/AssistantPanel.svelte |

Bản tối: thêm hậu tố `Dark` cho Welcome, Environments, Settings, Cookies, CommandPalette, Import, History, Runner, GraphQL, Realtime, Git, Assistant, cùng `MainDark` và ba trang Design System. Mọi màn hình khác tự đổi sang tối qua class `.mac.dark`, không có style riêng.

Các artboard `AuthTypes`, `EditorDetails`, `SidebarOps`, `WorkspaceSwitch`, `SidebarFilter`, `ErrorToast`, `NativeMenus`, `EmptyState`, `DragDrop`, `ScriptsTests`, `MainDark`, `MainVi` là cùng một màn hình chính ở các trạng thái khác nhau. Tham số trạng thái nằm trong thẻ `<dc-import … >` của file tương ứng.

## 8. Thứ tự code đề xuất

1. **Khung và token:** chép `mac.css` thành `styles/tokens.css` + `styles/components.css`; dựng cửa sổ Tauri (title bar overlay, sidebar nổi), đổi sáng/tối, Reduce Motion.
2. **Bộ `lib/ui`:** các component ở mục 4, kèm một trang nội bộ hiển thị mọi trạng thái để so với `DSControls.png`, `DSComponents.png`.
3. **Màn hình chính** (M1): sidebar, tab, dòng URL, khung request/response, status bar. So với `Main.png`, `MainDark.png`, `MainVi.png`.
4. **Workspace và Settings** (M1): Welcome, NewWorkspace, WorkspaceSettings, Settings, FileConflict.
5. Các nhóm còn lại theo thứ tự phase trong `ROADMAP.md`.

Mỗi màn hình xong thì chụp sáng + tối để nghiệm thu theo UC69.

## 9. Chưa xong hoặc chưa kiểm chứng

- Số phiên bản và giới hạn tốc độ trong `UpdateAbout`, `Docs`, `Welcome` còn là chỗ trống (`[VERSION]`, `[NEW VERSION]`, `[LIMIT]`).
- Icon trong artboard là hình thay thế, chưa phải Lucide thật.
- Chưa có thiết kế riêng cho Windows và Linux.
- Chưa vẽ các màu accent hệ thống khác xanh.
- Runner chưa có lối vào nhìn thấy được trên sidebar (hiện qua menu, ⌘K).
- GraphQL và gRPC chưa có các nút copy / tải về ở khung response như màn hình chính.
- Tương phản màu được chọn theo hướng đạt WCAG AA nhưng chưa đo tự động từng cặp; nên thêm bước kiểm tra từ `tokens.json`.
- Tương tác trong artboard (gõ, chọn, kéo thả) là mô phỏng để xem hành vi, chưa phải đặc tả đầy đủ từng trường hợp biên.
