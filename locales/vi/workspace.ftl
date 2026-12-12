# Bộ chọn workspace (đầu sidebar), sheet Workspace mới, Welcome và câu hỏi trước khi chuyển.

workspace-switch-label = Đổi workspace, đang mở { $name }
workspace-switch-caption = Workspace
workspace-switch-new = Workspace mới…
workspace-switch-open = Mở thư mục…
workspace-switch-reveal = Hiện trong Finder
workspace-switch-manage = Quản lý workspace…
workspace-switch-search = Tìm workspace
workspace-switch-recent = Workspace gần đây
workspace-switch-actions = Thao tác workspace
workspace-switch-none = Không có workspace nào khớp
workspace-switch-missing = Không tìm thấy thư mục
workspace-readonly = Chỉ đọc: workspace này được lưu bởi phiên bản Sendrook mới hơn nên không thể lưu thay đổi.
workspace-pick-open = Chọn thư mục workspace
workspace-pick-location = Chọn thư mục cho workspace mới
workspace-switch-title = Chuyển workspace?
workspace-switch-body =
    { $count ->
        [one] Một request có thay đổi chưa lưu.
       *[other] { $count } request có thay đổi chưa lưu.
    } Lưu trước khi chuyển, hoặc chuyển và bỏ các thay đổi.
workspace-switch-cancel = Huỷ
workspace-switch-discard = Chuyển, không lưu
workspace-switch-save = Lưu rồi chuyển

workspace-new-title = Workspace mới
workspace-new-subtitle = Workspace là một thư mục file YAML. Đưa vào Git để chia sẻ.
workspace-new-name = Tên
workspace-new-name-placeholder = orders-api
workspace-new-location = Vị trí
workspace-new-location-hint = Thư mục workspace được tạo bên trong
workspace-new-location-none = Chưa chọn thư mục
workspace-new-choose = Chọn…
workspace-new-start = Bắt đầu với
workspace-new-template-empty = Trống
workspace-new-template-empty-desc = Chỉ sendrook.yaml và một collection
workspace-new-template-demo = Request mẫu
workspace-new-template-demo-desc = Ví dụ httpbin cho mọi kiểu body và auth
workspace-new-window = Mở trong cửa sổ mới
workspace-new-cancel = Huỷ
workspace-new-create = Tạo

workspace-welcome-title = Sendrook
workspace-welcome-version = Phiên bản { $version }
workspace-welcome-actions = Bắt đầu
workspace-welcome-new = Workspace mới…
workspace-welcome-new-hint = Thư mục trống, hoặc bắt đầu từ request mẫu
workspace-welcome-open = Mở thư mục…
workspace-welcome-open-hint = Thư mục bất kỳ có sendrook.yaml
workspace-welcome-import = Nhập…
workspace-welcome-import-hint = Postman, Insomnia, OpenAPI, Swagger, Bruno, HAR, cURL
workspace-welcome-show = Hiện cửa sổ này khi mở Sendrook
workspace-welcome-recent = Workspace gần đây
workspace-new-template-import = Import…
workspace-new-template-import-desc = Postman, Insomnia, OpenAPI, Bruno, HAR
workspace-new-git = Tạo kho Git
workspace-new-git-hint = git init, commit đầu tiên với các file của workspace
workspace-new-git-missing = Máy chưa cài Git nên không tạo được kho
workspace-new-gitignore = Thêm .gitignore
workspace-new-gitignore-off = Tắt: .gitignore vẫn giữ .sendrook/ và .env ngoài Git
workspace-new-gitignore-hint = Giữ .env, trạng thái tab cục bộ và secret ngoài Git
workspace-new-tree = Sẽ tạo
workspace-new-tree-requests = ({ $count } request)
workspace-new-tree-not-in-git = không nằm trong Git
workspace-new-tree-import = (các collection từ file bạn chọn)
workspace-not-trusted = · chưa tin cậy
