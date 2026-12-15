# Thẻ biến: rê chuột hoặc bấm vào {{token}} để xem giá trị lấy từ đâu, sửa hoặc thêm biến còn thiếu.
# Chữ cho biến hỏi khi gửi và biến secret dùng lại `template-prompt-hint` và `template-secret-hint` (template.ftl).

var-card-label = Biến { $name }
var-card-source = Lấy từ
var-card-value = Giá trị
var-card-empty = Giá trị rỗng
var-card-save = Lưu
var-card-undefined = Chưa định nghĩa
var-card-scope = Thêm vào
var-card-add = Thêm biến

# Nơi giá trị của biến được lấy (lớp của nó).
var-card-layer-global = Biến toàn cục
var-card-layer-collection = Collection
var-card-layer-folder = Thư mục
var-card-layer-environment = Môi trường
var-card-layer-env_file = Tệp .env
var-card-layer-prompt = Hỏi khi gửi
var-card-layer-override = Request này
var-card-layer-data = Tệp dữ liệu
var-card-layer-local = Máy này

# Token không có giá trị lưu sẵn.
var-card-dynamic = Được tạo mỗi lần gửi request.
var-card-env = Đọc từ biến môi trường hệ thống khi gửi. Giá trị không được hiển thị.
var-card-response = Lấy từ response của { $name } khi gửi.

# Biến đoạn chữ đang chọn thành biến.
var-card-selection-title = Thêm vào môi trường
var-card-name = Tên biến
var-card-name-invalid = Bắt đầu bằng chữ cái hoặc _, sau đó là chữ, số, _, . hoặc -.
var-card-name-exists = { $name } đã có ở đó. Giá trị sẽ được thay.
var-card-menu-add = Thêm vào môi trường…
