# Xác thực của request, thư mục hoặc collection: kiểu, trường, xác thực kế thừa và token OAuth 2.0.

auth-type = Kiểu
auth-type-inherit = Kế thừa từ cha
auth-type-none = Không xác thực
auth-type-basic = Basic Auth
auth-type-bearer = Bearer Token
auth-type-api-key = API Key
auth-type-digest = Digest Auth
auth-type-oauth2 = OAuth 2.0
auth-type-aws-sigv4 = AWS Signature v4
auth-type-jwt = JWT Bearer
auth-type-oauth1 = OAuth 1.0a
auth-type-plugin = { $label } (từ plugin)
auth-type-plugin-missing = { $plugin } · { $auth_type } (chưa cài)
auth-plugin-banner = { $state ->
    [missing] Chưa cài plugin { $plugin }. Request dùng kiểu xác thực này sẽ dừng trước khi gửi.
   *[disabled] Plugin { $plugin } chưa được bật. Request dùng kiểu xác thực này sẽ dừng trước khi gửi.
  }
auth-plugin-banner-open = Mở Extensions
auth-optional = không bắt buộc
auth-inherit = Kế thừa từ cấp trên
auth-inherit-from = Kế thừa từ { $kind } “{ $name }”
auth-inherit-on = Bật: request này dùng xác thực đặt ở cấp trên
auth-inherit-off = Tắt: request này có xác thực riêng

auth-field-username = Tên đăng nhập
auth-field-password = Mật khẩu
auth-field-token = Token
auth-field-prefix = Tiền tố
auth-field-key = Khóa
auth-field-value = Giá trị
auth-field-add-to = Gắn vào
auth-field-algorithm = Thuật toán
auth-field-qop = Mức bảo vệ (qop)
auth-field-grant = Cấp quyền
auth-field-auth-url = URL ủy quyền
auth-field-device-url = URL ủy quyền thiết bị
auth-field-token-url = URL lấy token
auth-field-client-id = Client ID
auth-field-client-secret = Client secret
auth-field-scope = Phạm vi (scope)
auth-field-audience = Audience
auth-field-resource = Resource
auth-field-callback-url = URL callback
auth-field-pkce = Dùng PKCE
auth-field-client-auth = Cách xác thực client
auth-field-token-prefix = Tiền tố token
auth-field-auto-refresh = Tự làm mới token
auth-field-extra-params = Tham số token bổ sung
auth-field-access-key = Access key
auth-field-secret-key = Secret key
auth-field-session-token = Session token
auth-field-region = Vùng (region)
auth-field-service = Dịch vụ
auth-field-secret = Khóa bí mật
auth-field-secret-base64 = Khóa bí mật mã hóa Base64
auth-field-private-key = Khóa riêng (PEM)
auth-field-key-path = Tệp khóa riêng
auth-field-header-json = Header (JSON)
auth-field-payload-json = Payload (JSON)
auth-field-query-key = Tên tham số query
auth-field-signature-method = Phương thức ký
auth-field-consumer-key = Consumer key
auth-field-consumer-secret = Consumer secret
auth-field-token-secret = Token secret
auth-field-callback = Callback
auth-field-verifier = Verifier
auth-field-realm = Realm
auth-field-include-body-hash = Kèm hash của body

auth-option-auto = Theo máy chủ
auth-option-add-to-header = Header
auth-option-add-to-query = Tham số query
auth-option-add-to-body = Body dạng form
auth-option-grant-client-credentials = Client credentials
auth-option-grant-authorization-code-pkce = Authorization code + PKCE
auth-option-grant-authorization-code = Authorization code
auth-option-grant-device-code = Device code
auth-option-grant-password = Mật khẩu
auth-option-client-auth-basic = Header Basic Auth
auth-option-client-auth-body = Trong body của request

# $type là kiểu xác thực (auth-type-*), $kind là auth-owner-*, $name là tên người dùng đặt.
auth-inherited-from = Đang dùng { $type } từ { $kind } { $name }
auth-inherited-none = Không xác thực: không thư mục hay collection nào phía trên đặt xác thực
auth-owner-collection = collection
auth-owner-folder = thư mục
auth-inherited-open = Sửa
auth-inherited-open-label = Sửa xác thực của { $name }

auth-oauth2-section = Token OAuth 2.0
auth-token-options = Tùy chọn token
auth-oauth2-get-token = Lấy token mới
auth-oauth2-cancel = Hủy đăng nhập
auth-oauth2-waiting = Đang chờ đăng nhập…
auth-oauth2-no-token = Chưa có token
auth-oauth2-token-valid = Access token còn hiệu lực
auth-oauth2-token-expired = Access token đã hết hạn
auth-oauth2-token-expires = Hết hạn { $date }
auth-oauth2-token-expires-in = Hết hạn sau { $time }
auth-oauth2-token-expired-at = Đã hết hạn { $date }
auth-oauth2-token-no-expiry = Token { $type }, không hết hạn
auth-oauth2-refresh-auto = tự làm mới trước { $seconds } giây
auth-oauth2-refresh-yes = có lưu refresh token
auth-oauth2-refresh-no = không có refresh token
auth-oauth2-clear = Xóa
auth-secret-keychain-mac = Secret · Keychain của macOS
auth-secret-keychain = Secret · keychain của hệ thống
auth-oauth2-callback-ok = Đăng nhập xong. Bạn có thể đóng cửa sổ này và quay lại Sendrook.
auth-oauth2-callback-failed = Đăng nhập thất bại. Hãy quay lại Sendrook và thử lại.

auth-device-title = Đăng nhập trên trang của nhà cung cấp
auth-device-instructions = Mở trang dưới đây và nhập mã này:
auth-device-code-label = Mã đăng nhập
auth-device-open = Mở trang
auth-device-cancel = Hủy
