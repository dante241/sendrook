# Hộp thoại import: chọn file hoặc dán văn bản, xem trước số đếm rồi import.

import-title = Import
import-pick = Chọn file…
import-text-label = Hoặc dán lệnh cURL, collection hay spec
import-preview-text = Xem trước
import-commit = Import
import-cancel = Huỷ
import-steps = Các bước import
import-step-source = Nguồn
import-step-review = Xem lại
import-step-done = Xong
import-file-label = File
import-review-format = Định dạng
import-review-contents = Nội dung
import-into = Import vào
import-into-workspace = Workspace { $name }, collection mới
import-into-path = { $parent } / { $name }
import-back = Quay lại
import-close = Xong
import-done-hint = Hoàn tác từ thanh trạng thái hoặc bằng ⌘Z.
import-count-collections = { $count } collection
import-count-folders = { $count } folder
import-count-requests = { $count } request
import-count-environments = { $count } environment
import-count-globals = { $count } biến toàn cục
import-count-examples = { $count } example
import-warnings-title = Cảnh báo
import-done = Đã import { $count } mục
import-undo = Hoàn tác
import-undo-env-kept = Đã hoàn tác; các environment đã import được giữ lại
import-format-postman_collection = Collection Postman
import-format-postman_environment = Environment Postman
import-format-postman_globals = Biến toàn cục Postman
import-format-insomnia4 = Insomnia (v4)
import-format-insomnia5 = Insomnia (v5)
import-format-open_api3 = OpenAPI 3
import-format-curl = Lệnh cURL

import-hint = Chưa ghi gì cho tới khi bạn bấm Import
import-col-item = Mục
import-col-requests = Request
import-source-text = Văn bản đã dán
import-secrets = Secret tìm thấy
import-secrets-hint = { $platform ->
    [mac] Lưu trong Keychain, không bao giờ nằm trong file workspace
   *[other] Lưu trong kho khoá của hệ thống, không bao giờ nằm trong file workspace
  }
import-secrets-to = { $platform ->
    [mac] { $count } → Keychain
   *[other] { $count } → kho khoá
  }
import-scripts-examples = Script và example
import-scripts-examples-hint = Giữ cùng request · { $count } response đã lưu
import-warnings-count = { $count } cảnh báo
import-warnings-hint = Mọi trường bị bỏ qua hay thay đổi đều ghi ở đây kèm vị trí. Hoàn tác cả lần import bằng ⌘Z.
import-no-warnings = Không có gì bị bỏ qua hay thay đổi.
import-commit-requests = Import { $count } request
