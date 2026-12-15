# Cửa sổ Tiện ích mở rộng: theme và mẫu ở thanh bên, mục đang chọn ở bên phải.

extensions-window-title = Tiện ích mở rộng
extensions-section-themes = Giao diện
extensions-section-templates = Mẫu
extensions-badge-request = yêu cầu
extensions-badge-snippet = đoạn mẫu
extensions-install = Cài từ tệp…
extensions-templates-empty = Mở một workspace để quản lý mẫu của nó
extensions-templates-none = Lưu một yêu cầu làm mẫu để thấy nó ở đây
extensions-cancel = Huỷ

# Chi tiết theme
extensions-theme-modes = { $modes ->
    [both] Sáng và Tối
    [dark] Chỉ Tối
   *[light] Chỉ Sáng
  }
extensions-theme-subtitle = Giao diện · { $modes } · { $source }
extensions-theme-builtin = Có sẵn
extensions-use-theme = Dùng giao diện này
extensions-in-use = Đang dùng
extensions-export = Xuất…
extensions-export-title = Xuất giao diện
extensions-remove = Gỡ
extensions-remove-title = Gỡ “{ $name }”?
extensions-remove-message = Tệp giao diện được chuyển vào Thùng rác. Nếu đang dùng, Sendrook Default sẽ thay thế.
extensions-remove-confirm = Gỡ giao diện
extensions-gallery = Giao diện
extensions-import-theme = Nhập giao diện…
extensions-theme-file-title = Chọn tệp giao diện
extensions-theme-file-filter = Giao diện Sendrook

# Xem trước tệp giao diện trước khi cài
extensions-preview-title = Cài “{ $name }”?
extensions-preview-author = Tác giả: { $author }
extensions-preview-replaces = Đã có giao diện cùng tên: Thay thế sẽ ghi đè, Cài sẽ giữ cả hai.
extensions-preview-warnings = Cảnh báo
extensions-preview-install = Cài
extensions-preview-replace = Thay thế
extensions-preview-failed = Không mở được tệp giao diện

# Chi tiết mẫu
extensions-template-subtitle = { $kind ->
    [snippet] Đoạn mẫu
   *[request] Mẫu yêu cầu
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
