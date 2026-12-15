# Sheet import: chọn file hay thư mục, thả vào hoặc dán văn bản, xem lại lô rồi import.

import-title = Import
import-pick = Chọn các file…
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
import-close = Xong
import-done-hint = Hoàn tác từ thanh trạng thái hoặc bằng ⌘Z.
import-done = Đã import { $count } mục
import-undo = Hoàn tác
import-undo-env-kept = Đã hoàn tác; các environment đã import được giữ lại
import-format-postman_collection = Postman v2.1
import-format-postman_environment = Postman env
import-format-postman_globals = Postman globals
import-format-insomnia4 = Insomnia v4
import-format-insomnia5 = Insomnia v5
import-format-open_api3 = OpenAPI 3
import-format-curl = cURL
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
import-scripts-examples-hint = { $scripts } script giữ cùng request · { $examples } response đã lưu
import-warnings-count = { $count } cảnh báo
import-warnings-hint = Mọi trường bị bỏ qua hay thay đổi đều ghi ở đây kèm vị trí. Hoàn tác cả lần import bằng ⌘Z.
import-no-warnings = Không có gì bị bỏ qua hay thay đổi.
import-commit-requests = Import { $count } request

# Nhiều nguồn cùng lúc: file và thư mục đã chọn, thả vào cửa sổ, các hàng của bảng Xem lại.
import-format-bruno = Bruno
import-format-har = HAR 1.2
import-format-swagger2 = Swagger 2.0
import-format-plugin = { $label } (từ plugin)
import-title-files = Import { $count } file
import-caption-dropped = { $platform ->
    [macos] Thả từ Finder · chưa ghi gì cho tới khi bạn bấm Import
   *[other] Thả vào cửa sổ · chưa ghi gì cho tới khi bạn bấm Import
  }
import-pick-folder = Chọn thư mục…
import-add-files = Thêm file…
import-add-files-files = File…
import-add-files-folder = Thư mục…
import-row-include = Gồm { $name }
import-row-folder = { $name }/ ({ $count } .bru)
import-row-environment = { $rename ->
    [none] Environment "{ $name }"
   *[other] Environment "{ $name }" → { $rename }
  }
import-row-globals = Biến toàn cục · { $count } biến
import-warning-location = { $source } › { $location }
import-drop-title = Thả để import
import-drop-caption = { $count ->
    [1] { $name }
   *[other] { $count } file · { $name }, …
  }
