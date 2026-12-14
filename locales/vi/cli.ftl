cli-about = Sendrook, client gọi API
cli-usage = Cách dùng:
cli-heading-commands = Lệnh
cli-heading-arguments = Tham số
cli-heading-options = Tuỳ chọn
cli-help = In trợ giúp
cli-version = In phiên bản
cli-lang = Ngôn ngữ thông báo, ví dụ en hoặc vi (mặc định: LC_ALL, rồi LANG)
cli-init-about = Tạo workspace mới trong một thư mục
cli-init-dir = Thư mục của workspace mới
cli-init-name = Tên workspace (mặc định: tên thư mục)
cli-send-about = Gửi một request .req.yaml và in body của phản hồi
cli-send-file = File request (.req.yaml)
cli-send-include = In dòng trạng thái và header trước body
cli-send-timing = In thời gian từng giai đoạn ra stderr
cli-send-env = Environment dùng khi gửi, theo tên hoặc id (mặc định: environment đang chọn)
cli-send-var = Đặt biến cho lần gửi này, KEY=VALUE; lặp được, giá trị sau thắng
cli-send-var-invalid = cần KEY=VALUE với KEY không rỗng
cli-send-env-file = Đọc biến từ file dotenv; ghi đè biến của environment
cli-send-strict = Báo lỗi và không gửi khi template có cảnh báo
cli-send-cookie-jar = Nạp cookie từ file JSON này trước khi gửi và lưu lại sau khi gửi (file chưa có = jar rỗng)
cli-send-cacert = Tin thêm các chứng chỉ CA trong file PEM này; lặp được
cli-send-trust = Chạy script và lệnh MCP server cục bộ của workspace này cho lần gửi này dù workspace chưa được tin (không lưu lựa chọn tin)
cli-format = Định dạng đầu ra: human (mặc định) hoặc json (một tài liệu JSON cho máy đọc trên stdout)
cli-cancelled = Đã huỷ
cli-grpc-status-message = Thông báo trạng thái: { $message }
cli-io = Ghi thất bại: { $message }
cli-cookie_jar = Không đọc hoặc ghi được cookie jar { $path }: { $message }
cli-timing-dns = DNS
cli-timing-connect = Kết nối
cli-timing-tls = TLS
cli-timing-ttfb = Byte đầu tiên
cli-timing-download = Tải về
cli-timing-total = Tổng
cli-timing-ms = { $ms } ms
cli-help-import = Nhập file và thư mục Postman, Insomnia, OpenAPI 3, Swagger 2.0, Bruno, HAR hoặc curl vào workspace
cli-import-paths = File hoặc thư mục cần nhập
cli-import-workspace = Thư mục workspace nhận dữ liệu nhập
cli-import-dry-run = Chỉ in những gì sẽ được nhập; không thay đổi gì
cli-import-source = { $name } ({ $format }): { $collections } collection, { $folders } thư mục, { $requests } request, { $environments } environment, { $examples } ví dụ
cli-help-export = Xuất request thành code, hoặc collection/thư mục thành collection Postman, HAR hoặc tài liệu OpenAPI 3 (Bruno và Swagger 2.0 chỉ nhập)
cli-export-path = File request (.req.yaml), hoặc thư mục collection/thư mục con
cli-export-as = Định dạng xuất
cli-export-env = Environment dùng cho snippet, theo tên hoặc id (mặc định: environment đang chọn)
cli-export-output = Ghi vào file này thay vì stdout
cli-export-written = Đã ghi vào { $path }
cli-test-pass = [test] đạt { $name }
cli-test-fail = [test] không đạt { $name }: { $error }
cli-run-about = Chạy một workspace, collection, folder hoặc request và báo kết quả (mã thoát 0 đạt, 1 có test hỏng, 2 có lỗi, 130 đã huỷ)
cli-run-path = Thư mục workspace, thư mục collection hoặc folder, hoặc file request (.req.yaml)
cli-run-env = Environment dùng cho lần chạy, theo tên hoặc id (mặc định: environment đang chọn)
cli-run-iterations = Số vòng lặp, tối thiểu 1 (mặc định: mỗi dòng dữ liệu một vòng, không có dữ liệu thì 1)
cli-run-data = File dữ liệu CSV hoặc JSON; mỗi dòng là dữ liệu của một vòng lặp
cli-run-delay-request = Chờ bấy nhiêu mili giây giữa hai request
cli-run-bail = Dừng ở test hỏng hoặc lỗi đầu tiên
cli-run-folder = Chỉ chạy folder này (theo tên); lặp được
cli-run-trust = Chạy script của workspace này cho lần chạy này dù workspace chưa được tin (không lưu lựa chọn tin)
cli-run-reporter = Các file báo cáo cần ghi, cách nhau bằng dấu phẩy: junit, json, html
cli-run-reporter-junit-export = Ghi báo cáo JUnit XML vào file này (mặc định: sendrook-reports/<đích>-<thời điểm>.xml)
cli-run-reporter-json-export = Ghi báo cáo JSON vào file này (mặc định: sendrook-reports/<đích>-<thời điểm>.json)
cli-run-reporter-html-export = Ghi báo cáo HTML vào file này (mặc định: sendrook-reports/<đích>-<thời điểm>.html)
cli-run-iteration = Vòng lặp { $index }/{ $count }
cli-run-item = { $name }  { $method } { $status } { $reason }  { $ms } ms
cli-run-item-error = { $name }  { $method } thất bại
cli-run-summary = { $requests } request: { $passed } đạt, { $failed } hỏng, { $errors } lỗi, { $skipped } bỏ qua; { $tests } test, { $tests_failed } hỏng; { $ms } ms
cli-run-report-written = Đã ghi báo cáo vào { $path }
cli-load-about = Kiểm thử tải một collection, folder hoặc request: các người dùng ảo gửi nó trong một khoảng thời gian; in một dòng mỗi giây và một bản tóm tắt (mã thoát 0 xong, 1 có ngưỡng hỏng, 2 có lỗi, 130 đã huỷ)
cli-load-path = Thư mục workspace, thư mục collection hoặc folder, hoặc file request (.req.yaml)
cli-load-folder = Chỉ tải folder này (theo tên); lặp được
cli-load-env = Environment dùng cho lần kiểm thử, theo tên hoặc id (mặc định: environment đang chọn)
cli-load-var = Đặt một biến cho lần kiểm thử tải này, KEY=VALUE; lặp được, giá trị sau cùng thắng
cli-load-env-file = Đọc biến từ file dotenv; chúng ghi đè environment
cli-load-vus = Số người dùng ảo (tối đa 100 nếu không có --no-limits)
cli-load-rps = Số request mỗi giây mong muốn trên tất cả người dùng (tối đa 500 nếu không có --no-limits; mặc định: nhanh nhất có thể)
cli-load-duration = Thời gian gửi, ví dụ 30s, 2m, 1m30s (tối đa 10m nếu không có --no-limits)
cli-load-ramp-up = Khoảng thời gian để các người dùng lần lượt bắt đầu, không quá thời lượng
cli-load-no-limits = Cho phép nhiều người dùng, request mỗi giây và thời gian hơn mức trần mặc định
cli-load-max-error-rate = Hỏng (mã thoát 1) khi tỉ lệ lỗi vượt phần trăm này, ví dụ 1 hoặc 1%
cli-load-max-p95 = Hỏng (mã thoát 1) khi độ trễ phân vị 95 vượt thời lượng này, ví dụ 500ms
cli-load-reporter = Các file báo cáo cần ghi, cách nhau bằng dấu phẩy: json, html
cli-load-reporter-json-export = Ghi báo cáo JSON vào file này (mặc định: sendrook-reports/<đích>-load-<thời điểm>.json)
cli-load-reporter-html-export = Ghi báo cáo HTML vào file này (mặc định: sendrook-reports/<đích>-load-<thời điểm>.html)
cli-load-tick = { $second }s  { $requests } req  { $errors } lỗi  p95 { $p95 } ms  { $vus } VU
cli-load-summary-requests = Số request: { $requests } ({ $rps } req/s)
cli-load-summary-errors = Lỗi: { $errors } ({ $rate } %)
cli-load-summary-latency = Độ trễ: p50 { $p50 } ms, p95 { $p95 } ms, p99 { $p99 } ms
cli-load-summary-dropped = Bị bỏ: { $dropped }
cli-load-threshold-error-rate = Ngưỡng tỉ lệ lỗi: { $actual } % (tối đa { $limit } %) { $passed ->
        [yes] đạt
       *[no] hỏng
    }
cli-load-threshold-p95 = Ngưỡng p95: { $actual } ms (tối đa { $limit } ms) { $passed ->
        [yes] đạt
       *[no] hỏng
    }
