# Tin cậy workspace: Alert trước lần gửi đầu tiên sẽ chạy script, và trạng thái tin cậy ở Cài đặt workspace.

trust-title = Bạn có tin các script trong “{ $name }”?
# $parts: các phần khác 0 của số đếm, đã nối sẵn (trust-part-*).
trust-body = { $origin ->
    [git] Workspace này đến từ Git và có
   *[other] Workspace này có
  } { $total } script ({ $parts }). Script chạy trong sandbox nhưng đọc được biến của bạn và gửi được request.
trust-part-collection = collection
trust-part-folders = { $count } thư mục
trust-part-requests = { $count } request
trust-hint = Không tin cậy thì bạn vẫn gửi được mọi request; script và test của chúng bị bỏ qua.
trust-action-trust = Tin cậy workspace
trust-action-deny = Không chạy script
trust-action-review = Xem script…
trust-badge = Script cần được tin cậy
trust-state-trusted = Đã tin cậy
trust-state-untrusted = Chưa tin cậy
trust-explain = Request vẫn được gửi, script bị bỏ qua cho đến khi bạn tin cậy workspace này.
trust-explain-trusted = Script pre-request và test chạy khi bạn gửi.
trust-revoke = Bỏ tin cậy
trust-open = Tin cậy…
trust-open-only = Chỉ đổi được tin cậy từ cửa sổ của workspace đang mở.
trust-part-commands = { $count } lệnh cục bộ
trust-hint-commands = Lệnh MCP cục bộ chỉ chạy khi bạn tin cậy workspace này.
