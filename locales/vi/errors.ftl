# Câu báo lỗi và cảnh báo; key là mã lỗi với `.` đổi thành `-`.

http-invalid_url = URL không hợp lệ { $url }: { $reason }
http-invalid_request = Request không hợp lệ: { $reason }
http-read_file = Không đọc được { $path }: { $message }
http-dns = Không phân giải được host { $host }: { $message }
http-connect = Không kết nối được tới { $addr }: { $message }
http-tls = Lỗi TLS: { $message }
http-timeout = Không có phản hồi sau { $ms } ms
http-io = Lỗi mạng: { $message }
http-protocol = Lỗi giao thức HTTP: { $message }
http-too_many_redirects = Đã dừng sau { $max } lần chuyển hướng
http-proxy = Lỗi proxy: { $message }
http-body = Không đọc được body của request: { $message }
http-pac = Lỗi cấu hình proxy tự động (PAC): { $message }
http-proxy_auth = Proxy từ chối thông tin đăng nhập (407)

workspace-parse = { $path } dòng { $line }, cột { $column }: { $message }
workspace-io = Không truy cập được { $path }: { $message }
workspace-format_too_new = Định dạng workspace phiên bản { $found } mới hơn phiên bản hỗ trợ { $supported }; workspace được mở ở chế độ chỉ đọc
workspace-not_found = { $path } không tồn tại
workspace-in_use = { $path } đang mở trong một cửa sổ; hãy đóng trước
workspace-not_recent = { $path } không có trong danh sách workspace gần đây
workspace-move_target_exists = { $path } đã tồn tại
workspace-invalid_name = Tên workspace không được để trống, và vì là tên thư mục nên không được chứa / hay \ hoặc là . hay ..
workspace-git_failed = Đã tạo workspace nhưng git { $step } bị lỗi: { $reason }
workspace-git_not_empty = Đã tạo workspace nhưng không tạo kho Git: { $path } đã có sẵn file
workspace-git_inside_repo = Đã tạo workspace nhưng không tạo kho Git mới: { $path } đã nằm trong một kho Git
workspace-serialize = Không lưu được { $path }: { $message }
workspace-path_outside = { $path } nằm ngoài thư mục workspace
workspace-read_only = Workspace đang ở chế độ chỉ đọc
workspace-order_missing_file = { $path }: mục { $entry } trong thứ tự không có file
workspace-duplicate_id = { $path }: trùng id { $id }, đã bỏ qua file
import-curl_not_curl = Đây không phải lệnh curl
import-curl_syntax = Lệnh curl sai cú pháp ở vị trí { $position }
import-curl_missing_url = Lệnh curl không có URL
import-curl_unsupported_option = Tuỳ chọn curl { $option } ở vị trí { $position } chưa được hỗ trợ và đã bị bỏ qua
import-unknown_format = Không nhận ra định dạng của file này
import-empty = Không có gì để import
import-json = JSON không hợp lệ ở dòng { $line }, cột { $column }
import-yaml = YAML không hợp lệ ở dòng { $line }, cột { $column }
import-unsupported_version = Chưa hỗ trợ { $format } phiên bản { $version }
import-invalid = Dữ liệu import không hợp lệ ở { $location }: { $reason }
import-too_large = File lớn hơn { $limit } byte
import-unreadable = Không đọc được { $path }
import-preview_expired = Bản xem trước import đã hết hạn; hãy xem trước file lại
import-too_many_files = Có hơn { $limit } file cần import
import-batch_too_large = Tổng dung lượng các file cần import lớn hơn { $limit } byte
import-no_sources = Không có gì để import
import-nothing_selected = Hãy chọn ít nhất một mục để import
import-unknown_item = Mục { $key } không có trong bản xem trước import; hãy xem trước lại
import-auth_unsupported = { $location }: chưa hỗ trợ Auth “{ $kind }”, đặt thành No Auth
import-auth_param_unmapped = { $location }: chưa hỗ trợ tham số OAuth2 { $key }, đã bỏ qua
import-script_kept = { $location }: script được giữ lại nhưng không chạy
import-graphql_as_raw = { $location }: body GraphQL được import dạng văn bản thô
import-file_outside_workspace = { $location }: file { $path } nằm ngoài workspace
import-body_disabled = { $location }: body đang tắt nên không được import
import-resource_skipped = { $location }: chưa hỗ trợ { $kind }, đã bỏ qua
import-template_tag = { $location }: thẻ template { $tag } được giữ dạng văn bản
import-var_flattened = { $location }: biến { $key } đã được làm phẳng
import-ref_cycle = { $location }: tham chiếu vòng { $ref }
import-external_ref = { $location }: không theo tham chiếu ngoài { $ref }
import-server_ignored = { $location }: đã bỏ qua server { $url }
import-example_truncated = { $location }: ví dụ sinh ra quá lớn nên đã bị cắt bớt
import-duplicate_id = { $location }: id { $id } bị dùng nhiều lần; bản trùng đã bị bỏ qua
import-parent_cycle = { $location }: { $id } nằm trong vòng cha–con nên đã bị bỏ qua
import-too_deep = { $location }: thư mục lồng sâu hơn { $limit } cấp đã bị bỏ qua
import-env_renamed = Môi trường “{ $from }” đã có, đã đổi tên thành “{ $to }”
import-global_exists = Biến toàn cục { $key } đã tồn tại và được giữ nguyên
import-bru_syntax = Cú pháp .bru không hợp lệ ở dòng { $line } { $file }
import-block_kept = { $location }: chưa hỗ trợ khối { $block }; đã giữ lại nhưng không có tác dụng
import-bruno_secret_empty = { $location }: biến secret { $key } được import rỗng; Bruno không xuất giá trị secret
import-file_skipped = Đã bỏ qua { $file } ({ $reason ->
        [empty] file rỗng
        [not_bru] không phải file .bru
        [symlink] liên kết tượng trưng
        [not_regular] không phải file thường
        [unreadable] không đọc được
       *[unknown_format] không nhận ra định dạng
    })
import-credential_masked = { $location }: giá trị header { $header } đã được thay bằng placeholder
import-har_pseudo_headers = { $location }: đã bỏ { $count } pseudo-header HTTP/2
import-har_file_part = { $location }: file trong body form không được ghi lại nên đã bỏ qua
import-swagger_form_file = { $location }: trường file formData của Swagger được chuyển thành multipart

export-not_a_request = Chỉ request mới xuất được thành code
export-not_a_container = Chỉ collection hoặc folder mới xuất được
export-not_an_item = { $path } không phải request, folder hay collection
export-write = Không ghi được { $path }
export-credential_masked = { $location }: thông tin xác thực đã được thay bằng placeholder
export-header_unsupported = { $lang }: không biểu diễn được header { $name }, đã bỏ qua
export-setting_unsupported = { $lang }: không biểu diễn được thiết lập { $setting }, đã bỏ qua
export-auth_unsupported = { $lang }: không biểu diễn được xác thực { $auth }, đã bỏ qua
export-example_body_skipped = { $location }: body của example không được xuất
export-field_dropped = { $location }: { $format ->
        [har] HAR 1.2
        [openapi3] OpenAPI 3
       *[postman] Postman
    } không có chỗ cho mục này nên đã bỏ qua
export-duplicate_operation = { $location }: { $method } { $path } đã được request khác xuất nên đã bỏ qua
export-file_content_skipped = { $location }: nội dung file không được xuất

format-json_invalid = JSON không hợp lệ ở dòng { $line }, cột { $column }
format-xml_invalid = XML không hợp lệ ở dòng { $line }, cột { $column }

request-path_param_empty = Tham số đường dẫn { $name } đang trống

engine-not_found = Không tìm thấy mục { $id }
engine-no_workspace = Chưa mở workspace nào
engine-blocking_in_async = Lời gọi chặn được gọi từ mã async
engine-runtime = Lỗi runtime: { $message }
engine-internal = Lỗi nội bộ: { $message }
engine-invalid_move = Không thể di chuyển mục này tới đó
engine-undo_expired = Không còn gì để hoàn tác
engine-no_response = Tab này chưa có phản hồi
engine-bad_regex = Biểu thức chính quy không hợp lệ: { $reason }
engine-settings_parse = File cài đặt { $path } không hợp lệ ở dòng { $line }, cột { $column }
engine-invalid_tab = Tab { $tab } không hợp lệ
engine-console_missing = Bản ghi console { $id } không còn nữa
engine-console_limit = Phần chọn lớn hơn { $limit } byte; hãy chép ít bản ghi hơn

settings-stale_revision = Cài đặt vừa đổi ở cửa sổ khác; hãy thử lại
settings-shortcut_invalid = Phím tắt cho { $command } không hợp lệ
settings-shortcut_conflict = Phím tắt cho { $command } đã được { $other } dùng

window-transfer_failed = Không thể chuyển tab sang cửa sổ khác
window-transfer_expired = Việc chuyển tab đã hết hạn
window-tab_not_owned = Tab này thuộc cửa sổ khác

response-invalid_json = Phản hồi không phải JSON hợp lệ (dòng { $line }, cột { $column })
response-invalid_filter = Bộ lọc { $language } không hợp lệ: { $reason }
response-filter_runtime = Bộ lọc bị lỗi: { $reason }
response-unsupported_body = Không thể lọc hay so sánh nội dung phản hồi này
response-snapshot_missing = Phản hồi này không còn nữa
response-document_missing = Kết quả này không còn nữa
response-job_exists = Bộ lọc hoặc phép so sánh này đang chạy

transform-timeout = Bộ lọc hoặc phép so sánh chạy quá lâu và đã bị dừng

example-not_found = Không tìm thấy ví dụ { $id }
example-invalid_name = Tên ví dụ không hợp lệ
example-asset_missing = Thiếu file ví dụ { $path }
workspace-example_orphan = { $path }: ví dụ của request không tồn tại, đã bỏ qua
workspace-example_asset_missing = { $path }: thiếu file nội dung ví dụ
# `target` chỉ có ở lỗi khi bỏ cả workspace vào Thùng rác (khi đó không xoá gì).
workspace-trash_unavailable = { $target ->
        [workspace] { $path }: không dùng được Thùng rác nên chưa xoá gì
       *[other] { $path }: không dùng được Thùng rác nên file đã bị xoá hẳn (vẫn hoàn tác được trong phiên này)
    }

app-invalid_link = Chỉ mở được liên kết http và https

template-prompt_required = Hãy nhập giá trị cho: { $keys }
template-strict = Có { $count } cảnh báo template; chế độ nghiêm ngặt không gửi
template-chain_ambiguous = Có nhiều request cùng tên { $ref }
template-chain_cycle = Các request phụ thuộc vòng: { $path }
template-chain_failed = Gửi { $ref } thất bại ({ $code })
template-undefined = Biến { $name } chưa được định nghĩa
template-unknown_dynamic = Biến động { $name } không tồn tại
template-recursion = Biến { $name } lồng quá sâu hoặc tự tham chiếu
template-chain_unknown = Không có request tên { $ref }
template-chain_no_response = { $ref } chưa có phản hồi
template-chain_no_match = Không có gì trong phản hồi của { $ref } khớp { $path }
template-chain_multiple = Có { $count } giá trị trong phản hồi của { $ref } khớp { $path }; biến được giữ nguyên
template-chain_not_json = Phản hồi của { $ref } không phải JSON
template-invalid_response = { $name } không phải tham chiếu response(...) hợp lệ

env-not_found = Không tìm thấy environment { $name }
env-ambiguous = Có nhiều environment khớp { $name }
env-duplicate_name = Đã có environment tên { $name }
env-invalid_name = Tên environment không được để trống
env-variable_not_found = Environment này không có biến { $name }
env-local_secret = { $name } là biến bí mật: giá trị nằm trong keychain, không dùng giá trị local

vars-stale_revision = Biến đã thay đổi kể từ lúc đọc; hãy tải lại rồi thử lại
# `line` vắng khi cả file không đọc được; số nào cũng khớp một loại số nhiều (`other`),
# arg vắng không khớp gì, nên `none` (mặc định) là câu không có dòng.
vars-env_file_invalid = { $line ->
        [other] Không đọc được file env { $path }, dòng { $line }
       *[none] Không đọc được file env { $path }
    }
vars-env_line_invalid = { $path } dòng { $line }: dòng không hợp lệ, đã bỏ qua
vars-env_file_unreadable = { $path }: không đọc được dạng văn bản UTF-8, đã bỏ qua
vars-secret_unavailable = Không lấy được secret { $name }: không có kho secret; biến được giữ nguyên
vars-secret_in_file = { $path }: secret { $name } có giá trị trong file; giá trị bị bỏ qua và xoá ở lần lưu kế

secret-store_unavailable = Không có kho secret nào dùng được
secret-locked = Kho secret đang khoá; hãy mở bằng passphrase
secret-bad_passphrase = Sai passphrase của kho secret
secret-backend = Lỗi kho secret: { $message }
secret-not_secret = { $key } không phải biến secret
secret-name_taken = Đã có biến tên { $name } và biến đó không phải secret
secret-span_invalid = Vùng chọn không khớp với nội dung trường
secret-plaintext = Có thể là { $kind ->
        [aws_access_key] khoá truy cập AWS
        [jwt] JWT
        [github_token] token GitHub
        [slack_token] token Slack
        [stripe_key] khoá Stripe
        [google_api_key] khoá API Google
        [private_key] khoá riêng tư
        [bearer] bearer token
        [sensitive_query] tham số query chứa secret
        [sensitive_header] header chứa secret
        [auth_field] secret của auth
       *[other] secret
    } viết dạng văn bản thô; hãy chuyển vào biến secret

auth-header_overridden = Header { $name } bạn tự đặt được gửi thay cho header do auth thêm
response-not_decompressed = Đang tắt giải nén: phần thân { $encoding } hiển thị đúng như khi nhận
auth-oauth2_login_required = Hãy đăng nhập OAuth 2.0 để lấy token
auth-oauth2_token_failed = Yêu cầu token OAuth 2.0 thất bại ({ $status }): { $error }
auth-oauth2_state_mismatch = Phản hồi đăng nhập OAuth 2.0 không khớp yêu cầu (sai state)
auth-oauth2_timeout = Hết thời gian đăng nhập OAuth 2.0
auth-oauth2_callback_unsupported = Callback URL của OAuth 2.0 phải là URL http loopback
auth-oauth2_denied = Đăng nhập OAuth 2.0 bị từ chối
auth-oauth2_expired = Mã thiết bị OAuth 2.0 đã hết hạn; hãy đăng nhập lại
auth-flow_unknown = Phiên đăng nhập này không còn chạy
auth-digest_challenge_invalid = Challenge Digest từ server không hợp lệ: { $reason }
auth-jwt_key_invalid = Khoá ký JWT không hợp lệ: { $reason }
auth-jwt_claims_invalid = Claims JWT không hợp lệ: { $reason }
auth-sigv4_invalid = Cấu hình AWS Signature v4 không hợp lệ: { $reason }
auth-oauth1_invalid = Cấu hình OAuth 1.0a không hợp lệ: { $reason }
auth-unsupported = Kiểu auth này chưa được hỗ trợ

cookies-stale_revision = Cookie đã thay đổi kể từ lúc đọc; hãy tải lại rồi thử lại
cookies-invalid_file = File cookie không hợp lệ: { $reason }
history-unavailable = Không dùng được lịch sử: { $reason }
history-too_new = Cơ sở dữ liệu lịch sử do phiên bản Sendrook mới hơn tạo (phiên bản { $found }, bản này chỉ biết { $known })
history-io = Không đọc hoặc ghi được cơ sở dữ liệu lịch sử
history-not_found = Mục lịch sử { $id } không còn nữa
history-parent_missing = Thư mục hoặc collection { $id } để lưu vào không còn nữa
response-history_missing = Mục lịch sử { $id } của response đang so sánh không còn nữa
settings-invalid_history_limit = { $field } phải trong khoảng { $min } đến { $max }
settings-invalid_data_dir = Không dùng được { $path } làm thư mục dữ liệu ({ $reason })
settings-data_dir_unsaved = Hãy lưu hoặc bỏ { $count } request chưa lưu trước
history-write_failed = Lần gửi này chưa được ghi vào lịch sử: { $reason }
history-masked_fields = Các giá trị đã che không được khôi phục: { $fields }
settings-data_dir_copy_failed = Không dời được thư mục dữ liệu, vẫn dùng thư mục cũ: { $reason }
settings-data_dir_cleanup_failed = Đã dời dữ liệu nhưng không xoá được thư mục cũ { $path }
settings-data_dir_unavailable = Không dùng được thư mục dữ liệu { $path }, đang dùng thư mục mặc định
script-error = Lỗi script ở { $location }: { $message }
script-timeout = Script ở { $location } chạy quá { $limit_ms } ms
script-memory = Script ở { $location } dùng hết bộ nhớ ({ $limit_mb } MB)
script-cancelled = Script ở { $location } đã bị huỷ
script-no_environment = Chưa chọn environment nên script ở { $location } không đặt được biến environment
script-skipped_untrusted = Đã bỏ qua { $count } script vì workspace này chưa được tin cậy
script-body_truncated = Script ở { $location } chỉ thấy { $limit } byte đầu của body response
script-logs_truncated = Output console của script ở { $location } bị cắt sau { $limit } dòng
workspace-trust_required = { $commands ->
    [0] { $name } có { $total } script; hãy tin cậy workspace để chạy chúng
   *[other] { $total ->
        [0] { $name } có { $commands } lệnh cục bộ; hãy tin cậy workspace để chạy chúng
       *[other] { $name } có { $total } script và { $commands } lệnh cục bộ; hãy tin cậy workspace để chạy chúng
        }
    }
workspace-script_kept = Script Postman { $listen } ở { $location } được giữ lại nhưng không chạy

run-data_unsupported = { $path }: file dữ liệu phải là .csv hoặc .json, không phải .{ $extension }
run-data_io = Không đọc được file dữ liệu { $path }: { $message }
run-data_invalid = { $path } dòng { $line }{ $column ->
    [one] , cột { $column }
    [other] , cột { $column }
   *[none] {""}
  }: { $message }
run-data_empty = File dữ liệu { $path } không có hàng nào
run-folder_not_found = Không có folder { $name } trong đích chạy
run-request_not_in_target = Request { $id } không thuộc đích chạy
run-not_a_target = { $path } không phải workspace, collection, folder hay request
run-iterations_invalid = Số lần lặp phải từ 1 trở lên, không phải { $value }
run-busy = Cửa sổ này đang có một lần chạy
run-no_report = Chưa có lần chạy nào xong để xuất
run-report_write = Không ghi được báo cáo { $path }: { $message }
assert-mismatch = Mong đợi { $op } { $expected }, nhận { $actual }
assert-no_match = { $path } không khớp gì trong body response
assert-header_missing = Response không có header { $name }
assert-not_a_number = { $value } không phải là số
assert-invalid_regex = { $pattern } không phải biểu thức chính quy hợp lệ
assert-schema_invalid = Response không khớp schema: { $errors }
assert-no_operation = Tài liệu OpenAPI không có response { $status } cho { $method } { $path }
assert-spec_unsupported = Phiên bản OpenAPI hoặc JSON Schema này chưa được hỗ trợ
assert-file = Không đọc được file schema { $path }
assert-body_too_large = Body response quá lớn để kiểm tra
assert-not_json = Body response không phải JSON
import-assertion_kept = { $location }: chưa hỗ trợ toán tử assertion { $operator }; đã giữ dòng lại nhưng không có tác dụng
export-assertions_dropped = { $location }: assertion không được xuất
load-invalid = Thiết lập load { $field } không hợp lệ
load-cap_exceeded = Thiết lập load { $field } vượt giới hạn { $max }; dùng --no-limits để vượt
load-duration_invalid = Thời lượng { $value } không hợp lệ; dùng số kèm ms, s, m hoặc h, ví dụ 30s
load-threshold_invalid = Ngưỡng { $value } không hợp lệ
report-unsupported = Report này không ghi được dạng { $kind }
load-remote_target = Load test gửi tới { $host }, không phải máy này; chỉ load test server của bạn
load-scripts_skipped = Script không chạy khi load test; assertion vẫn chạy
load-busy = Cửa sổ này đang có một load test chạy
load-no_report = Chưa có load test nào xong để xuất
monitor-schedule_invalid = Lịch { $value } không hợp lệ; dùng 1 đến 1440 phút hoặc biểu thức cron năm trường
monitor-failed = { $has_environment ->
        [no] { $target }
       *[other] { $target } ({ $environment })
    } { $streak ->
        [1] lỗi { $streak } lần
       *[other] lỗi { $streak } lần liên tiếp
    }: { $cause ->
        [tests_failed] { $failed_tests } kiểm thử không đạt
       *[other] { $cause }
    }
saved-name_required = Hãy nhập tên
saved-not_found = Không có mục đã lưu với id { $id }
run_history-not_found = Không có lần chạy đã ghi với id { $id }
graphql-variables_invalid = Biến GraphQL không phải JSON hợp lệ (dòng { $line }, cột { $column })
graphql-introspection_failed = Không tải được schema GraphQL ({ $status }): { $message }
graphql-schema_too_large = Schema GraphQL dài { $bytes } byte, vượt giới hạn { $max }
ws-handshake_failed = Server từ chối kết nối WebSocket (mã { $status })
ws-accept_invalid = Server gửi khoá chấp nhận WebSocket không hợp lệ
ws-subprotocol_invalid = Server chọn subprotocol { $protocol } không có trong yêu cầu
ws-json_invalid = Message không phải JSON hợp lệ (dòng { $line }, cột { $column })
ws-binary_invalid = Message nhị phân không phải base64 hợp lệ
ws-message_too_large = Message dài { $bytes } byte, vượt giới hạn { $max }
sse-bad_response = Không phải luồng sự kiện (mã { $status }, kiểu nội dung { $content_type })
sse-event_too_large = Sự kiện dài { $bytes } byte, vượt giới hạn { $max }
session-busy = Tab này đã có một kết nối đang mở
session-not_open = Tab này không có kết nối nào đang mở
session-receive_only = Kết nối này chỉ nhận message
session-close_code_invalid = { $code } không phải mã đóng hợp lệ
session-message_not_found = Message { $seq } không còn trong log
send-kind_unsupported = Không gửi được request { $kind } theo cách này
export-kind_unsupported = Không export được request { $kind } theo cách này
http-cancelled = Request đã bị huỷ
session-post_skipped = Script sau phản hồi và assertion không chạy với kết nối sống
run-kind_skipped = Đã bỏ qua một request { $kind }; lần chạy chỉ gửi request HTTP, GraphQL và SOAP
export-kind_skipped = Một request { $kind } không được đưa vào bản export
grpc-h2_required = Server không dùng HTTP/2, mà gRPC cần HTTP/2
grpc-reflection_unavailable = Server không hỗ trợ reflection ({ $status }); hãy thêm file .proto của nó
grpc-proto_not_found = Không tìm thấy file .proto { $file }
grpc-proto_invalid = { $file } dòng { $line }, cột { $column }: { $message }
grpc-method_not_found = Method { $method } không có trong danh sách service
grpc-message_invalid = Message không hợp lệ (dòng { $line }, cột { $column }): { $message }
grpc-metadata_invalid = Giá trị của metadata nhị phân { $name } không phải base64 hợp lệ
grpc-message_too_large = Message dài { $bytes } byte, vượt giới hạn { $max }
grpc-compression_unsupported = Server gửi message nén bằng { $encoding }, kiểu nén này chưa được hỗ trợ
grpc-header_reserved = Header { $name } do gRPC tự đặt; giá trị của bạn không được gửi
grpc-auth_unsupported = Auth { $type } không dùng được với gRPC; lời gọi đã gửi không kèm auth
mcp-spawn_failed = Không khởi động được { $program }: { $reason }
mcp-server_exited = Server MCP đã thoát (mã { $code }): { $stderr }
mcp-http_status = Server MCP trả về mã HTTP { $status }
mcp-rpc_error = Server MCP trả về lỗi { $code }: { $message }
mcp-arguments_invalid = Arguments không phải JSON hợp lệ (dòng { $line }, cột { $column })
mcp-timeout = Server MCP không trả lời { $method } kịp thời
mcp-version_unsupported = Server MCP dùng phiên bản giao thức { $version }, phiên bản này chưa được hỗ trợ
mcp-message_too_large = Message MCP dài { $bytes } byte, vượt giới hạn { $max }
mcp-call_missing = Hãy chọn một tool, resource hoặc prompt để gọi
mcp-input_required = Server cần thêm dữ liệu đầu vào; hãy trả lời trong một MCP client hỗ trợ việc này
mcp-list_truncated = Chỉ hiện 1000 mục { $kind } đầu tiên
import-grpc_proto_not_imported = File .proto của một request gRPC không được import; hãy thêm chúng trong request
graphql-operation_not_found = Tài liệu GraphQL không có operation tên { $name }
graphql-init_payload_invalid = Payload khởi tạo không phải một object JSON (tại { $line }:{ $column })
graphql-ack_timeout = Server không xác nhận kết nối trong { $ms } ms
graphql-subscription_rejected = Server từ chối subscription ({ $code }): { $reason }
graphql-subscription_error = Subscription bị lỗi: { $message }
sio-handshake_failed = Bắt tay Socket.IO thất bại với mã { $status }
sio-open_invalid = Server không gửi gói open Engine.IO hợp lệ
sio-connect_error = Server Socket.IO từ chối kết nối: { $message }
sio-connect_timeout = Server Socket.IO không chấp nhận kết nối trong { $ms } ms
sio-ping_timeout = Server Socket.IO không gửi ping trong { $ms } ms
sio-packet_invalid = Server gửi một gói không phải Socket.IO hợp lệ: { $preview }
sio-emit_invalid = { $reason ->
    [reserved] Tên event này do Socket.IO dành riêng
    [not_array] Tham số phải là một mảng JSON
    *[empty] Hãy nhập tên event
    }
sio-payload_too_large = Gói dài { $bytes } byte, vượt giới hạn { $max } của server
sio-auth_invalid = Payload xác thực không phải một object JSON (tại { $line }:{ $column })
session-cmd_unsupported = { $cmd ->
    [emit] Kết nối này không emit được event Socket.IO
    [publish] Kết nối này không publish được message MQTT
    [subscribe] Kết nối này không subscribe được topic MQTT
    [unsubscribe] Kết nối này không unsubscribe được topic MQTT
    *[send] Kết nối này không gửi message thô
    }
sio-ack_timeout = Không nhận được ack cho message { $id } kịp thời
import-value_coerced = Một giá trị tại { $location } không phải JSON hợp lệ nên được giữ dạng chữ
mqtt-connect_refused = Broker MQTT từ chối kết nối ({ $code }: { $reason })
mqtt-connack_timeout = Broker MQTT không chấp nhận kết nối trong { $ms } ms
mqtt-packet_invalid = Broker gửi một gói không phải MQTT hợp lệ: { $preview }
mqtt-payload_too_large = Gói MQTT dài { $bytes } byte, vượt giới hạn { $max }
mqtt-ping_timeout = Broker MQTT không trả lời ping trong { $ms } ms
mqtt-topic_invalid = { $topic } không phải topic hợp lệ để publish
mqtt-filter_invalid = { $filter } không phải bộ lọc topic hợp lệ
mqtt-qos_invalid = QoS { $qos } không hợp lệ; hãy dùng 0, 1 hoặc 2
mqtt-client_id_required = MQTT 3.1.1 cần client ID khi tắt clean session
mqtt-auth_unsupported = MQTT chỉ gửi xác thực Basic dưới dạng tên người dùng và mật khẩu; xác thực { $auth } không được gửi
mqtt-version_fallback = Broker không hỗ trợ MQTT 5; đã kết nối bằng MQTT 3.1.1
mqtt-publish_lost = Message { $packet_id } chưa được xác nhận trước khi kết nối đóng
soap-wsdl_invalid = WSDL { $location } không hợp lệ (tại { $line }:{ $column }): { $message }
soap-wsdl_unsupported = WSDL dùng { $feature }, tính năng này chưa được hỗ trợ
soap-wsdl_fetch_failed = Tải WSDL { $location } thất bại với mã { $status }
soap-wsdl_too_large = { $max ->
        [32] WSDL nhập { $bytes } tài liệu, vượt giới hạn { $max } tài liệu
       *[other] Tài liệu WSDL dài { $bytes } byte, vượt giới hạn { $max } byte
    }
soap-wsdl_missing = Hãy nhập URL hoặc file WSDL trước
soap-operation_not_found = WSDL không có operation { $operation }
soap-no_soap_port = WSDL không có port SOAP
soap-fault = Lỗi SOAP { $code }: { $reason } { $detail }
spec-not_found = Không tìm thấy spec { $path }
spec-path_invalid = { $path } không phải là file trong thư mục specs
spec-exists = Đã có spec tên { $path }
spec-changed_on_disk = { $path } đã thay đổi trên đĩa
spec-too_large = Spec quá lớn ({ $bytes } byte, giới hạn { $max })
spec-not_utf8 = { $path } không phải văn bản UTF-8
spec-syntax = Lỗi cú pháp ở dòng { $line }, cột { $column }
spec-not_openapi = Không phải tài liệu OpenAPI
spec-version_unsupported = Chưa hỗ trợ OpenAPI phiên bản { $version }
spec-sync_expired = Spec đã đổi từ lúc xem trước. Hãy xem trước lại.
spec-sync_stale = Một request trong lần đồng bộ đã đổi hoặc bị chuyển chỗ từ lúc xem trước. Hãy xem trước lại.
spec-sync_unknown_item = Mục đồng bộ không xác định { $key }
spec-nothing_selected = Chưa chọn mục nào để đồng bộ
spec-schema_required = Thiếu trường bắt buộc { $property }
spec-schema_unknown_field = Trường không xác định { $property }
spec-schema_type = Cần { $want }, nhận được { $got }
spec-schema_enum = Giá trị phải là một trong { $allowed }
spec-schema_empty = Không được để trống
spec-schema_pattern = Giá trị không khớp { $pattern }
spec-schema_format = Giá trị không phải { $format } hợp lệ
spec-schema_invalid = Giá trị không hợp lệ ({ $keyword })
spec-operation_no_responses = Operation phải khai báo ít nhất một response
spec-ref_missing = Tham chiếu { $ref } không trỏ tới đâu
spec-ref_cycle = Tham chiếu { $ref } vòng lại chính nó
spec-ref_external = Không theo tham chiếu ngoài { $ref }
spec-operation_id_duplicate = Operation ID { $id } đã được { $first } dùng
spec-path_param_undeclared = Tham số path { $param } chưa được khai báo trong { $operation }
spec-path_param_unused = Tham số { $param } không có trong path của { $operation }
spec-path_param_not_required = Tham số path { $param } phải là bắt buộc
spec-path_param_empty = Path { $path } có tham số rỗng
spec-path_ambiguous = Path { $path } trùng nghĩa với { $other }
spec-operation_no_success = { $operation } không có response thành công
spec-response_no_description = Response thiếu mô tả
spec-summary_lowercase = Summary nên bắt đầu bằng chữ hoa
spec-operation_id_missing = { $operation } không có operation ID
spec-tag_undefined = Tag { $tag } chưa được định nghĩa
spec-no_servers = Chưa khai báo server nào
spec-component_unused = Component { $name } không được dùng
spec-path_trailing_slash = Path { $path } kết thúc bằng dấu gạch chéo
spec-info_no_description = API chưa có mô tả
spec-sync_duplicate_link = { $operation } được nhiều request liên kết; chỉ request đầu tiên được đồng bộ
spec-sync_undo_stale = { $name } đã đổi sau khi đồng bộ nên không được khôi phục
mock-port_in_use = Cổng { $port } đang được dùng
mock-bind_failed = Không thể lắng nghe trên 127.0.0.1:{ $port }: { $message }
mock-not_found = Không tìm thấy mock server { $id }
mock-already_running = Mock server { $id } đang chạy
mock-invalid_knobs = { $field } không hợp lệ: độ trễ từ 0 đến 60000 ms, tỉ lệ lỗi từ 0 đến 100 %
mock-example_skipped = Đã bỏ qua example { $name }: { $reason ->
        [too_large] body lớn hơn 16 MiB
       *[unreadable] không đọc được file body
    }
mock-no_response = Không có response nào của operation khớp với request
git-not_installed = Chưa cài Git. Hãy cài Git để dùng quản lý mã nguồn.
git-not_a_repo = Workspace này không nằm trong kho Git.
git-command_failed = Git { $step } bị lỗi: { $message }
git-auth_failed = Git không đăng nhập được vào remote: { $message }
git-no_upstream = Nhánh { $branch } chưa có nhánh upstream.
git-nothing_to_commit = Chưa có gì được stage để commit.
git-empty_message = Hãy viết thông điệp commit trước.
git-identity_missing = Git chưa biết bạn là ai. Hãy đặt user.name và user.email trong Git trước.
git-cancelled = Đã huỷ thao tác Git.
git-read_failed = Không đọc được kho Git: { $message }
git-not_conflicted = { $path } không có xung đột merge.
git-resolve_incomplete = Hãy chọn một bên cho mọi trường trước (còn { $missing }).
workspace-git_conflict = { $path } có dấu xung đột Git. Đang hiện phần của bạn cho đến khi giải xong xung đột.
color_theme-syntax = File theme không phải JSON hợp lệ (dòng { $line }, cột { $column }).
color_theme-schema_unsupported = File theme này dùng định dạng không được hỗ trợ: { $schema }.
color_theme-name_missing = File theme không có tên.
color_theme-no_variant = File theme không có cả bản sáng lẫn bản tối.
color_theme-too_large = File theme quá lớn ({ $bytes } byte, tối đa { $max }).
color_theme-not_found = Theme { $id } chưa được cài.
color_theme-builtin_readonly = Không thể gỡ theme có sẵn.
color_theme-no_store = Không cài được theme: không có thư mục cài đặt.
color_theme-unknown_key = Đã bỏ qua màu lạ “{ $key }” trong bản { $variant }.
color_theme-invalid_color = Màu “{ $key }” trong bản { $variant } không hợp lệ ({ $value }) và đã bị bỏ qua.
color_theme-invalid_font = Phông “{ $key }” trong bản { $variant } không hợp lệ và đã bị bỏ qua.
color_theme-low_contrast = Chữ có thể khó đọc trong bản { $variant } ({ $pair }, độ tương phản { $ratio }:1).
color_theme-missing = Theme đã chọn { $id } bị thiếu hoặc không hợp lệ; đang dùng Sendrook Default.
color_theme-file_skipped = Không đọc được file theme { $file } nên đã bỏ qua.
request_template-not_found = Template { $path } không tồn tại.
request_template-path_invalid = { $path } không phải file template trong workspace này.
request_template-exists = Đã có template tên “{ $name }”.
request_template-name_invalid = Không thể dùng “{ $name }” làm tên template.
request_template-snippet_empty = Snippet “{ $name }” không có header lẫn body.
request_template-not_request = { $path } là snippet, không phải template request.
request_template-no_headers = Snippet { $path } không có header để chèn.
request_template-parse = Không đọc được template { $path }.
request_template-credential_dropped = Giá trị của { $location } đã được bỏ khỏi template.
plugin-manifest_missing = Không tìm thấy manifest plugin trong { $file }.
plugin-manifest_invalid = Manifest plugin trong { $file } không hợp lệ ({ $reason }).
plugin-abi_unsupported = Plugin này cần giao diện plugin phiên bản { $abi }, Sendrook này chưa hỗ trợ.
plugin-export_missing = Plugin không cung cấp { $export }.
plugin-import_unknown = Plugin yêu cầu { $import }, thứ plugin không được dùng.
plugin-invalid_module = File plugin không phải module WebAssembly hợp lệ ({ $reason }).
plugin-path_unsafe = { $path } là liên kết hoặc không phải file thường nên không cài được.
plugin-too_large = { $file } quá lớn ({ $bytes } byte, tối đa { $max }).
plugin-exists = Đã cài một plugin có id { $plugin }.
plugin-no_store = Không cài được plugin: không có thư mục cài đặt.
plugin-prefix_taken = Tiền tố biến { $prefix } đã được plugin { $plugin } dùng.
plugin-function_taken = Hàm template { $name } đã do plugin { $plugin } cung cấp.
plugin-not_installed = Plugin { $plugin } chưa được cài.
plugin-disabled = Plugin { $plugin } chưa được bật.
plugin-approval_required = Hãy xem lại quyền của plugin { $plugin } trước khi bật.
plugin-auth_type_missing = Plugin { $plugin } không có kiểu xác thực { $auth_type }.
plugin-failed = Plugin { $plugin } gặp lỗi: { $message }
plugin-abi = Plugin { $plugin } trả về dữ liệu Sendrook không đọc được ({ $reason }).
plugin-timeout = Plugin { $plugin } không xong trong { $ms } ms.
plugin-memory = Plugin { $plugin } cần hơn { $max } byte bộ nhớ.
plugin-cancelled = Plugin { $plugin } đã bị huỷ.
plugin-trap = Plugin { $plugin } dừng vì lỗi ({ $reason }).
plugin-network_limit = Plugin { $plugin } gửi quá { $max } request trong một lần gọi.
plugin-permission_denied = Plugin { $plugin } không được phép dùng { $permission } ({ $target }).
plugin-function_unknown = Không plugin nào đang bật cung cấp hàm template { $name }.
plugin-changed = Plugin { $plugin } đã đổi trên đĩa; hãy xem lại quyền của nó.
plugin-missing = File của plugin { $plugin } bị thiếu hoặc hỏng.
ai-disabled = Trợ lý đang tắt. Hãy chọn nhà cung cấp trong Cài đặt.
ai-key_missing = Chưa lưu API key cho { $provider }.
ai-model_missing = Hãy nhập tên model cho { $provider } trong Cài đặt.
ai-question_empty = Hãy nhập câu hỏi trước.
ai-endpoint_missing = Hãy nhập base URL cho { $provider } trong Cài đặt.
ai-header_invalid = Header { $name } không dùng được làm header tuỳ chỉnh; thông tin xác thực đặt ở ô API key.
ai-timeout_invalid = Thời gian chờ phải từ 1 đến 3600 giây, không phải { $secs }.
ai-endpoint_invalid = Base URL { $url } không hợp lệ.
ai-endpoint_insecure = API key chỉ được gửi qua HTTPS; { $url } dùng HTTP thường.
ai-key_invalid = Nhà cung cấp từ chối API key.
ai-model_not_found = Nhà cung cấp không có model tên { $model }.
ai-rate_limited = { $retry_after ->
        [0] Nhà cung cấp đang giới hạn tần suất. Hãy thử lại sau.
       *[other] Nhà cung cấp đang giới hạn tần suất. Hãy thử lại sau { $retry_after } giây.
    }
ai-provider_error = Nhà cung cấp trả về { $status }: { $message }
ai-unreachable = Không kết nối được tới { $endpoint } ({ $cause }).
ai-timeout = Nhà cung cấp không trả lời kịp ({ $phase }, { $secs } giây).
ai-preview_expired = Bản xem trước này đã cũ. Hãy xem lại.
ai-busy = Trợ lý đang trả lời trong cửa sổ này.
ai-invalid_output = Không dùng được { $kind } được gợi ý ({ $reason }).
ai-reply_truncated = Câu trả lời bị cắt ở giới hạn kích thước.
ai-models_unavailable = Không lấy được danh sách model từ { $provider } ({ $cause }). Bạn vẫn có thể gõ tên model.
ai-tools_unavailable = Chế độ Agent không dùng được ở đây.
ai-tools_unsupported = Model { $model } không nhận công cụ. Tắt Agent hoặc chọn model khác.
ai-agent_round_limit = Trợ lý dừng sau { $max } bước. Hỏi lại để tiếp tục.
ai-conversation_too_long = Cuộc trò chuyện quá dài để gửi (hơn { $limit } byte). Hãy bắt đầu cuộc trò chuyện mới.
ai-conversation_missing = Cuộc trò chuyện này đã kết thúc. Hãy bắt đầu cuộc trò chuyện mới.
ai-tool_args_too_long = Model gửi dữ liệu công cụ hơn { $limit } byte; không có gì được chạy.
ai-tool_calls_limit = Model gọi hơn { $max } công cụ một lúc; phần còn lại bị bỏ qua.

# MCP server
mcp_server-port_in_use = Cổng { $port } đang được dùng. Hãy chọn cổng khác cho MCP server.
mcp_server-bind_failed = MCP server không lắng nghe được trên cổng { $port }: { $reason }
mcp_server-port_invalid = Không dùng được cổng { $port }. Hãy chọn cổng từ 1024 đến 65535.
mcp_server-token_unavailable = Không có keychain hệ thống nên MCP server không lưu được token truy cập.
mcp_server-token_rejected = Sendrook từ chối token truy cập. Hãy chép token hiện tại từ Settings, Assistant.
mcp_server-app_unreachable = Không kết nối được ứng dụng Sendrook trên cổng { $port }.
mcp_server-permission_denied = Bạn đã từ chối gửi { $request }.
mcp_server-permission_timeout = Không ai trả lời yêu cầu gửi { $request } trong { $seconds } giây.
mcp_server-permission_unavailable = Cần mở một cửa sổ Sendrook để hỏi bạn trước khi gửi.
mcp_server-busy = Có quá nhiều lần gửi đang chờ bạn trả lời. Hãy thử lại sau.
mcp_server-kind_unsupported = Không thể đọc hoặc gửi request loại { $kind } qua MCP server.
mcp_server-not_found = Không tìm thấy { $id }.
mcp_server-invalid_arguments = Tham số không hợp lệ: { $detail }
update-check_failed = Không kiểm tra được bản cập nhật: { $reason }
update-not_pending = Chưa có bản cập nhật nào sẵn sàng để cài. Hãy kiểm tra cập nhật trước.
update-install_failed = Không cài được bản cập nhật: { $reason }
update-signature_invalid = Chữ ký của bản cập nhật không hợp lệ; bản cập nhật chưa được cài.
