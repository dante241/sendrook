# Monitor: bảng và các lần chạy trong cửa sổ load test, sheet monitor, một lần chạy đã ghi, thẻ báo
# lỗi trong app và thông báo của hệ thống.

monitor-card-title = Monitor lỗi: { $name }
monitor-card-show-run = Xem lần chạy
monitor-card-mute = Tắt báo 1 giờ
monitor-notify-title = Monitor lỗi: { $name }
monitor-notify-body = { $has_environment ->
        [no] { $target }
       *[other] { $target } ({ $environment })
    }: { $cause ->
        [tests_failed] { $failed_tests } kiểm thử không đạt
       *[other] { $cause }
    }, { $streak ->
        [1] lỗi { $streak } lần
       *[other] lỗi { $streak } lần liên tiếp
    }

monitor-section-title = Monitor
monitor-section-caption = Chạy khi Sendrook đang mở, hoặc bằng cron + sendrook run
monitor-new = Monitor mới…
monitor-empty = Chưa có monitor nào
monitor-col-monitor = Tên
monitor-col-runs = Chạy
monitor-col-schedule = Lịch
monitor-col-last = Lần chạy trước
monitor-col-next = Lần tới
monitor-col-notify = Báo
monitor-runs-target = { $target } · { $environment }
monitor-schedule-every = Mỗi { $minutes } phút
monitor-schedule-short = { $minutes } phút
monitor-last-passed = Đạt
monitor-last-failed = Lỗi { $time }
monitor-last-cancelled = Đã huỷ
monitor-last-never = Chưa chạy
monitor-notify-on = Thông báo
monitor-notify-off = Tắt
monitor-menu-edit = Sửa

monitor-sheet-title-new = Monitor mới
monitor-sheet-title-edit = Sửa monitor
monitor-sheet-name = Tên
monitor-sheet-target = Đích
monitor-sheet-environment = Môi trường
monitor-sheet-environment-none = Không có môi trường
monitor-sheet-schedule = Lịch
monitor-sheet-every = Mỗi N phút
monitor-sheet-cron = Cron
monitor-sheet-minutes = Số phút
monitor-sheet-cron-expr = Biểu thức cron
monitor-sheet-notify = Thông báo
monitor-sheet-enabled = Bật
monitor-sheet-drafts-note = Lần chạy dùng cả thay đổi chưa lưu trong các cửa sổ đang mở
monitor-sheet-cancel = Huỷ
monitor-sheet-save = Lưu
monitor-sheet-delete = Xoá
monitor-delete-title = Xoá monitor “{ $name }”?
monitor-delete-cancel = Huỷ
monitor-delete-confirm = Xoá

monitor-runs-title = Các lần chạy của { $name }
monitor-runs-empty = Chưa có lần chạy nào
monitor-runs-col-started = Bắt đầu
monitor-runs-col-outcome = Kết quả
monitor-runs-col-duration = Thời lượng
monitor-runs-col-passed = Đạt
monitor-runs-col-failed = Lỗi
monitor-outcome-passed = Đạt
monitor-outcome-failed = Lỗi
monitor-outcome-error = Không chạy được
monitor-outcome-cancelled = Đã huỷ

monitor-record = Lần chạy đã ghi
monitor-record-facts = { $environment } · { $started } · { $duration }
monitor-record-facts-noenv = { $started } · { $duration }
monitor-record-totals = { $passed } đạt, { $failed } lỗi, { $errors } lỗi gửi
monitor-record-not-passed = Mục không đạt
monitor-record-all-passed = Mọi mục đều đạt
