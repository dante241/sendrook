---
title: Dòng lệnh (CLI)
description: Mọi lệnh sendrook cùng các cờ chính, mã thoát và biến môi trường, dùng cho script và CI.
sidebar:
  order: 2
---

Lệnh `sendrook` làm việc trên chính các file workspace mà ứng dụng trên máy tính dùng. Nó gửi một request, chạy collection kèm test và báo cáo, kiểm thử tải một endpoint, chạy mock server, và mở workspace cho ứng dụng AI qua MCP. Lệnh nào cũng in trợ giúp riêng với `--help`.

## Cờ toàn cục

| Cờ | Tác dụng |
|---|---|
| `--help`, `-h` | In trợ giúp của `sendrook` hoặc của một lệnh. |
| `--version`, `-V` | In phiên bản. |
| `--lang <TAG>` | Ngôn ngữ của thông báo, trợ giúp và báo cáo HTML, ví dụ `en` hoặc `vi`. |

Không có `--lang` thì ngôn ngữ lấy từ `LC_ALL`, rồi `LANG`, cuối cùng là tiếng Anh.

```sh
sendrook run ./api --lang vi
```

## sendrook init

Tạo workspace mới trong một thư mục. Workspace tạo bằng lệnh này được tin sẵn, nên script của nó chạy được.

```sh
sendrook init <DIR> [--name <NAME>]
```

| Tham số hoặc cờ | Ý nghĩa |
|---|---|
| `<DIR>` | Thư mục của workspace mới. |
| `--name <NAME>` | Tên workspace. Mặc định: tên thư mục. |

## sendrook send

Gửi một request `.req.yaml` và in body của phản hồi.

```sh
sendrook send <FILE> [--env <NAME_OR_ID>] [--var KEY=VALUE] [-i] [--timing]
```

| Cờ | Ý nghĩa |
|---|---|
| `-i`, `--include` | In dòng trạng thái và header trước body. |
| `--timing` | In thời gian từng giai đoạn (DNS, kết nối, TLS, byte đầu tiên, tải về, tổng) ra stderr. |
| `--env <NAME_OR_ID>` | Environment dùng khi gửi. Mặc định: environment đang chọn. |
| `--var KEY=VALUE` | Đặt biến cho lần gửi này. Lặp được; giá trị sau thắng. |
| `--env-file <PATH>` | Đọc biến từ file dotenv. Các biến này ghi đè environment. |
| `--strict` | Báo lỗi và không gửi khi template có cảnh báo. |
| `--cookie-jar <FILE>` | Nạp cookie từ file JSON này trước khi gửi và lưu lại sau khi gửi. File chưa có thì coi như jar rỗng. |
| `--cacert <PATH>` | Tin thêm các chứng chỉ CA trong file PEM này. Lặp được. |
| `--trust` | Chạy script và lệnh MCP server cục bộ của workspace cho lần gửi này dù workspace chưa được tin. Lựa chọn tin không được lưu. |
| `--format human\|json` | `json` in một tài liệu cho máy đọc trên stdout. |

`send` xử lý HTTP, query và mutation GraphQL, SOAP, và một lần gọi gRPC hoặc MCP. Request WebSocket, SSE, Socket.IO, MQTT và subscription GraphQL bị từ chối trước khi mở kết nối.

```sh
sendrook send users/list.req.yaml --env staging -i
```

## sendrook run

Chạy một workspace, collection, folder hoặc request và báo kết quả.

```sh
sendrook run <PATH> [--env <NAME_OR_ID>] [--data <FILE>] [--reporter junit,json,html]
```

| Cờ | Ý nghĩa |
|---|---|
| `--env <NAME_OR_ID>` | Environment dùng cho lần chạy. Mặc định: environment đang chọn. |
| `--iterations <N>` | Số vòng lặp, tối thiểu 1. Mặc định: mỗi dòng dữ liệu một vòng, không có dữ liệu thì 1. |
| `--data <FILE>` | File dữ liệu CSV hoặc JSON. Mỗi dòng là dữ liệu của một vòng lặp. |
| `--delay-request <MS>` | Chờ bấy nhiêu mili giây giữa hai request. |
| `--bail` | Dừng ở test hỏng hoặc lỗi đầu tiên. |
| `--folder <NAME>` | Chỉ chạy folder này, theo tên. Lặp được. |
| `--trust` | Chạy script của workspace cho lần chạy này dù workspace chưa được tin. Lựa chọn tin không được lưu. |
| `--reporter <LIST>` | Các file báo cáo cần ghi, cách nhau bằng dấu phẩy: `junit`, `json`, `html`. |
| `--reporter-junit-export <FILE>` | Đường dẫn báo cáo JUnit XML. |
| `--reporter-json-export <FILE>` | Đường dẫn báo cáo JSON. |
| `--reporter-html-export <FILE>` | Đường dẫn báo cáo HTML. |
| `--format human\|json` | `json` in một tài liệu cho máy đọc trên stdout. |

Không chỉ định đường dẫn thì báo cáo được ghi vào `sendrook-reports/<đích>-<thời điểm>.xml`, `.json` hoặc `.html`. `run` gửi HTTP, SOAP, query và mutation GraphQL; các loại request khác được bỏ qua kèm cảnh báo.

```sh
sendrook run ./api --env ci --reporter junit,html --bail
```

## sendrook load

Kiểm thử tải một collection, folder hoặc request: các người dùng ảo gửi nó trong một khoảng thời gian. Lệnh in một dòng mỗi giây và một bản tóm tắt.

```sh
sendrook load <PATH> [--vus <N>] [--rps <N>] [--duration <D>] [--max-p95 <D>]
```

| Cờ | Ý nghĩa |
|---|---|
| `--folder <NAME>` | Chỉ tải folder này, theo tên. Lặp được. |
| `--env <NAME_OR_ID>` | Environment dùng cho lần kiểm thử. Mặc định: environment đang chọn. |
| `--var KEY=VALUE` | Đặt biến cho lần kiểm thử này. Lặp được; giá trị sau cùng thắng. |
| `--env-file <PATH>` | Đọc biến từ file dotenv. Các biến này ghi đè environment. |
| `--vus <N>` | Số người dùng ảo. Mặc định 10, tối đa 100. |
| `--rps <N>` | Số request mỗi giây mong muốn trên tất cả người dùng, tối đa 500. Mặc định: nhanh nhất có thể. |
| `--duration <D>` | Thời gian gửi, ví dụ `30s`, `2m` hoặc `1m30s`. Mặc định `30s`, tối đa `10m`. |
| `--ramp-up <D>` | Khoảng thời gian để các người dùng lần lượt bắt đầu, không quá thời lượng. Mặc định `0s`. |
| `--no-limits` | Bỏ mức trần về số người dùng, request mỗi giây và thời lượng. |
| `--max-error-rate <P>` | Thoát với mã 1 khi tỉ lệ lỗi vượt phần trăm này, ví dụ `1` hoặc `1%`. |
| `--max-p95 <D>` | Thoát với mã 1 khi độ trễ phân vị 95 vượt thời lượng này, ví dụ `500ms`. |
| `--reporter <LIST>` | Các file báo cáo cần ghi, cách nhau bằng dấu phẩy: `json`, `html`. |
| `--reporter-json-export <FILE>` | Đường dẫn báo cáo JSON. |
| `--reporter-html-export <FILE>` | Đường dẫn báo cáo HTML. |
| `--format human\|json` | `json` in một tài liệu cho máy đọc trên stdout. |

Script không bao giờ chạy trong kiểm thử tải, và lệnh này không có cờ `--trust`. Riêng lỗi của request không làm lệnh thất bại; chỉ ngưỡng mới làm vậy.

```sh
sendrook load ./api/checkout --vus 50 --duration 2m --max-error-rate 1%
```

## sendrook import

Nhập file và thư mục Postman, Insomnia, OpenAPI 3, Swagger 2.0, Bruno, HAR hoặc curl vào workspace.

```sh
sendrook import <PATH>... --workspace <DIR> [--dry-run]
```

| Tham số hoặc cờ | Ý nghĩa |
|---|---|
| `<PATH>...` | File hoặc thư mục cần nhập. |
| `--workspace <DIR>` | Thư mục workspace nhận dữ liệu nhập. |
| `--dry-run` | Chỉ in những gì sẽ được nhập; không thay đổi gì. |

## sendrook export

Xuất request thành code, hoặc collection/folder thành collection Postman, HAR hoặc tài liệu OpenAPI 3. Bruno và Swagger 2.0 chỉ nhập được.

```sh
sendrook export <PATH> --as <ID> [--env <NAME_OR_ID>] [-o <FILE>]
```

| Tham số hoặc cờ | Ý nghĩa |
|---|---|
| `<PATH>` | File request (`.req.yaml`), hoặc thư mục collection/folder. |
| `--as <ID>` | Định dạng xuất. Với request: `curl`, `httpie`, `wget`, `rust-reqwest`, `js-fetch`, `python-requests`, `go-nethttp`, `php`, `java`, `csharp`, `swift`, `kotlin`. Với collection hoặc folder: `postman`, `har`, `openapi3`. |
| `--env <NAME_OR_ID>` | Environment dùng cho snippet. Mặc định: environment đang chọn. |
| `-o <FILE>` | Ghi vào file này thay vì stdout. |

```sh
sendrook export users/list.req.yaml --as curl
```

## sendrook mock

Chạy mock server từ một spec OpenAPI hoặc từ các example đã lưu của một collection trên `127.0.0.1` cho tới khi bấm Ctrl-C. Server tự tải lại khi bạn sửa spec hoặc example.

```sh
sendrook mock [SPEC_PATH] [--collection <NAME_OR_ID>] [--port <PORT>]
```

| Tham số hoặc cờ | Ý nghĩa |
|---|---|
| `[SPEC_PATH]` | File spec OpenAPI trong thư mục `specs/` của workspace. |
| `--collection <NAME_OR_ID>` | Phục vụ các example đã lưu của collection này. Khi có spec, nó thay cho các collection liên kết với spec. Cần spec, cờ này, hoặc cả hai. |
| `--port <PORT>` | Cổng trên `127.0.0.1`. Mặc định 4010; `0` chọn một cổng trống. |
| `--latency <MS>` | Độ trễ trước mỗi phản hồi, tính bằng mili giây (0 đến 60000). |
| `--error-rate <PCT>` | Tỉ lệ phần trăm request bị trả lỗi 500 giả lập (0 đến 100, ví dụ `5` hoặc `5%`). |
| `--seed <N>` | Hạt giống cho việc rút lỗi, để dãy kết quả lặp lại được. |
| `--format human\|json` | `json` in các dòng cho máy đọc trên stdout. |

```sh
sendrook mock specs/petstore.yaml --port 4010
```

## sendrook mcp

Phục vụ Sendrook cho ứng dụng AI qua stdio bằng Model Context Protocol. Stdout chỉ chứa JSON-RPC; mọi thông báo cho người đọc đi ra stderr.

```sh
sendrook mcp [PATH]
```

Khi ứng dụng trên máy tính đang chạy và đã bật MCP server, `sendrook mcp` nối thẳng tới ứng dụng: ứng dụng AI dùng được mọi tool của ứng dụng, và mỗi lần gửi được xác nhận trong ứng dụng. Nếu không, lệnh phục vụ các tool chỉ đọc cho `PATH` (mặc định: thư mục gần nhất từ thư mục hiện tại trở lên có chứa `sendrook.yaml`), và workspace đó phải được tin.

Trong Claude Desktop, thêm một server có lệnh là `sendrook` với tham số `mcp`:

```json
{ "mcpServers": { "sendrook": { "command": "sendrook", "args": ["mcp"] } } }
```

## Mã thoát

| Mã | Ý nghĩa |
|---|---|
| `0` | Xong. Với `run`, mọi test đều đạt. Với `mock`, đã dừng bằng Ctrl-C. |
| `1` | Lệnh thất bại: lỗi trong `send`, `init`, `import` hoặc `export`, test hỏng trong `run`, ngưỡng hỏng trong `load`. |
| `2` | Dùng sai (cờ lạ, thiếu tham số); `run`, `load`, `mock`, `mcp` không khởi động được (không có workspace, không tìm thấy environment, cổng đã bị chiếm); không ghi được báo cáo; hoặc một request trong `run` kết thúc bằng lỗi thay vì response, ví dụ lỗi kết nối hay timeout. |
| `130` | Đã huỷ bằng Ctrl-C trong lúc `send`, `run` hoặc `load`. Huỷ được ưu tiên hơn test hỏng hay ngưỡng hỏng. |

## Biến môi trường

| Biến | Ý nghĩa |
|---|---|
| `SENDROOK_DATA_DIR` | Thư mục chứa `settings.json`, nơi lưu danh sách workspace được tin. Ứng dụng dùng chung file này. Mặc định: thư mục dữ liệu của ứng dụng. |
| `SENDROOK_SECRET_STORE` | Nguồn lấy secret: `os` (keychain của hệ điều hành, mặc định), `file` (file mã hoá `.sendrook/secrets.age`) hoặc `none`. |
| `SENDROOK_SECRETS_PASSPHRASE` | Mật khẩu mở file secret mã hoá. CLI không bao giờ hỏi mật khẩu. |
| `LC_ALL`, `LANG` | Ngôn ngữ thông báo khi không có `--lang`. |

Secret mà CLI không đọc được sẽ giữ nguyên dạng `{{name}}` kèm cảnh báo; với `--strict`, `send` báo lỗi thay vì gửi.
