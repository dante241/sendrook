# Cửa sổ Tiện ích mở rộng: chủ đề màu và mẫu ở thanh bên, mục đang chọn ở bên phải.

extensions-window-title = Tiện ích mở rộng
extensions-section-themes = Chủ đề màu
extensions-section-templates = Mẫu
extensions-badge-request = mẫu request
extensions-badge-snippet = mẫu snippet
extensions-install = Cài từ tệp…
extensions-templates-empty = Mở một workspace để quản lý mẫu của nó
extensions-templates-none = Lưu một request thành mẫu để thấy nó ở đây
extensions-cancel = Huỷ

# Chi tiết chủ đề màu
extensions-theme-modes = { $modes ->
    [both] Sáng và Tối
    [dark] Chỉ Tối
   *[light] Chỉ Sáng
  }
extensions-theme-subtitle = Chủ đề màu · { $modes } · { $source }
extensions-theme-builtin = Có sẵn
extensions-use-theme = Dùng chủ đề này
extensions-in-use = Đang dùng
extensions-export = Xuất…
extensions-export-title = Xuất chủ đề
extensions-remove = Gỡ
extensions-remove-title = Gỡ “{ $name }”?
extensions-remove-message = Tệp chủ đề được chuyển vào Thùng rác. Nếu đang dùng, Sendrook Default sẽ thay thế.
extensions-remove-confirm = Gỡ chủ đề
extensions-gallery = Chủ đề màu
extensions-import-theme = Nhập chủ đề…
extensions-theme-file-title = Chọn tệp chủ đề
extensions-theme-file-filter = Chủ đề Sendrook

# Xem trước tệp chủ đề trước khi cài
extensions-preview-title = Cài “{ $name }”?
extensions-preview-author = Tác giả: { $author }
extensions-preview-replaces = Đã có chủ đề cùng tên: Thay thế sẽ ghi đè, Cài sẽ giữ cả hai.
extensions-preview-warnings = Cảnh báo
extensions-preview-install = Cài
extensions-preview-replace = Thay thế
extensions-preview-failed = Không mở được tệp chủ đề

# Chi tiết mẫu
extensions-template-subtitle = { $kind ->
    [snippet] Mẫu snippet
   *[request] Mẫu request
  } · { $path } · { $workspace }
extensions-template-headers = Header
extensions-template-body = Nội dung
extensions-template-rename = Đổi tên…
extensions-template-rename-title = Đổi tên mẫu
extensions-template-name = Tên
extensions-template-rename-ok = Đổi tên
extensions-template-delete = Xoá
extensions-template-delete-title = Xoá “{ $name }”?
extensions-template-delete-message = Tệp mẫu được chuyển vào Thùng rác.
extensions-template-delete-confirm = Xoá mẫu

# Plugin: mục ở thanh bên, chi tiết, duyệt quyền và cài đặt
extensions-section-plugins = Plugin
extensions-badge-new = mới
extensions-badge-off = tắt
extensions-plugin-subtitle = Plugin WASM · bản { $version } · { $file }
extensions-plugin-remove = Gỡ
extensions-plugin-remove-title = Gỡ plugin “{ $name }”?
extensions-plugin-remove-body = Sendrook chuyển các tệp của plugin vào Thùng rác. Request dùng kiểu xác thực của nó sẽ không gửi được cho tới khi cài lại.
extensions-plugin-asks = Plugin này xin quyền
extensions-plugin-asks-caption = Plugin chạy trong sandbox, không truy cập được tệp hay tiến trình. Bạn có thể đổi lại sau.
extensions-plugin-network = Gửi request qua Sendrook
extensions-plugin-variables = Đọc và ghi biến
extensions-plugin-variables-caption = Chỉ các biến nó tạo, có tiền tố
extensions-plugin-secrets = Đọc biến bí mật
extensions-plugin-secrets-caption = Giá trị các biến bí mật trong môi trường hiện tại
extensions-plugin-decline = Không bật
extensions-plugin-approve = Duyệt và bật
extensions-plugin-provides = Cung cấp
extensions-plugin-provides-auth = Kiểu xác thực “{ $label }”
extensions-plugin-provides-function = Hàm mẫu { $name }
extensions-plugin-provides-importer = Trình nhập “{ $label }”
extensions-plugin-provides-theme = Chủ đề màu “{ $name }”
extensions-plugin-limits = Giới hạn
extensions-plugin-limits-value = { $seconds } giây mỗi lần gọi · { $megabytes } MB bộ nhớ
extensions-plugin-source = Nguồn
extensions-plugin-themes = Chủ đề màu
extensions-install-files = Tệp…
extensions-install-folder = Thư mục…
extensions-plugin-file-title = Cài plugin hoặc chủ đề màu
extensions-plugin-folder-title = Cài thư mục plugin
extensions-plugin-replace-title = Thay “{ $name }” bản { $old } bằng bản { $new }?
extensions-plugin-replace-body = { $widens ->
    [true] Bản mới xin thêm quyền. Hãy xem lại trước khi nó chạy tiếp.
   *[false] Các quyền đã duyệt vẫn giữ nguyên.
  }
extensions-plugin-replace = Thay thế
