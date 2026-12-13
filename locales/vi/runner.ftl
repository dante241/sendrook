# Runner window: the run setup in the sidebar (order, environment, iterations, delay, data file,
# stop on first failure, unsaved drafts) and the matching CLI command.

runner-title = Runner
runner-setup = Thiết lập lần chạy
runner-order-title = Thứ tự chạy · kéo để đổi
runner-order-drag = Kéo để đổi thứ tự chạy

runner-unsaved-notice = { $count } request có thay đổi chưa lưu; lần chạy dùng bản đó
runner-unsaved-dot = Thay đổi chưa lưu
runner-save-all = Lưu tất cả

runner-env = Môi trường
runner-env-none = Không môi trường
runner-iterations = Số vòng
runner-iterations-invalid = Nhập số nguyên từ 1 trở lên
runner-delay = Độ trễ
runner-delay-unit = ms
runner-delay-invalid = Nhập số mili giây nguyên từ 0 trở lên
runner-data = Tệp dữ liệu
runner-data-rows = { $name } · { $rows } dòng
runner-data-choose = Chọn…
runner-data-clear = Bỏ
runner-data-pick = Chọn tệp dữ liệu CSV hoặc JSON
runner-data-filter = Tệp dữ liệu
runner-stop-on-failure = Dừng ở lỗi đầu tiên

runner-ci-title = Lần chạy tương tự trên CI
runner-ci-subset-note = CLI chạy mọi request của đích theo thứ tự cây, không chỉ các request đã tick theo thứ tự của bạn.

runner-retarget-title = Dừng lần chạy?
runner-retarget-message = Một lần chạy đang diễn ra. Dừng nó và chuyển Runner sang đích mới?
runner-retarget-ok = Dừng và chuyển
runner-retarget-cancel = Tiếp tục chạy

# Running and results: toolbar, summary, results table, detail card, export and the sent request.
runner-run = Chạy
runner-run-again = Chạy lại
runner-stop = Dừng
runner-results-title = Chạy “{ $name }”
runner-results-finished = Xong lúc { $time } · { $duration } · { $count } vòng
runner-results-running = Đang chạy…
runner-filter = Hiện
runner-filter-all = Tất cả
runner-filter-failed = Lỗi
runner-export = Xuất
runner-export-junit = JUnit XML
runner-export-json = Kết quả JSON
runner-export-html = Báo cáo HTML
runner-export-save = Lưu báo cáo lần chạy
runner-progress = { $done }/{ $total }
runner-progress-label = Số request đã gửi
runner-summary-passed = { $count } đạt
runner-summary-failed = { $count } trượt
runner-summary-avg = tb { $duration }
runner-summary-ratio = { $percent } phần trăm đạt
runner-col-request = Request
runner-col-status = Trạng thái
runner-col-time = Thời gian
runner-col-tests = Kiểm thử
runner-iteration = Vòng { $number }
runner-item-passed = Đạt
runner-item-failed = Lỗi
runner-item-error = Hỏng
runner-item-sending = Đang gửi
runner-item-not-run = chưa chạy
runner-item-skipped = Bỏ qua
runner-empty = Chạy để xem kết quả
runner-failed-empty = Lần chạy này không có gì lỗi
runner-banner-cancelled = Bạn đã dừng lần chạy. Các request chưa gửi hiện là chưa chạy.
runner-banner-stopped = Lần chạy dừng ở lỗi đầu tiên.
runner-banner-error = Lần chạy kết thúc vì lỗi. Các request chưa gửi hiện là chưa chạy.
runner-detail-title = { $name } · vòng { $number }
runner-detail-console = console:
runner-open-request = Mở request
runner-show-sent = Xem request đã gửi
runner-sent-title = Request đã gửi
runner-sent-no-body = Lần chạy không giữ body của request.
runner-sent-close = Đóng
