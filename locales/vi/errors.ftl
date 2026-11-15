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

workspace-parse = { $path } dòng { $line }, cột { $column }: { $message }
workspace-io = Không truy cập được { $path }: { $message }
workspace-format_too_new = Định dạng workspace phiên bản { $found } mới hơn phiên bản hỗ trợ { $supported }; workspace được mở ở chế độ chỉ đọc
workspace-not_found = { $path } không tồn tại
workspace-serialize = Không lưu được { $path }: { $message }
workspace-path_outside = { $path } nằm ngoài workspace
workspace-read_only = Workspace đang ở chế độ chỉ đọc
workspace-order_missing_file = { $path }: mục { $entry } trong thứ tự không có file
workspace-duplicate_id = { $path }: trùng id { $id }, đã bỏ qua file
import-curl_not_curl = Đây không phải lệnh curl
import-curl_syntax = Lệnh curl sai cú pháp ở vị trí { $position }
import-curl_missing_url = Lệnh curl không có URL
import-curl_unsupported_option = Tuỳ chọn curl { $option } ở vị trí { $position } chưa được hỗ trợ và đã bị bỏ qua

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
