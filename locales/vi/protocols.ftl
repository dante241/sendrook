# Loại request và editor GraphQL / realtime (WebSocket, SSE).

request-kind-http = HTTP
request-kind-graphql = GraphQL
request-kind-websocket = WebSocket
request-kind-sse = Server-Sent Events
request-kind-grpc = gRPC
request-kind-mcp = MCP
request-kind-socketio = Socket.IO

graphql-tab-query = Query
graphql-tab-variables = Biến
graphql-tab-docs = Tài liệu
graphql-run = Chạy
graphql-operation-label = Operation
graphql-completions-label = Gợi ý
graphql-subscription-hint = Subscription chạy qua WebSocket (graphql-ws)
graphql-subscribe = Đăng ký
graphql-stop = Dừng
graphql-ws-group = Subscription
graphql-ws-url = URL WebSocket
graphql-ws-url-placeholder = Giống URL của request (ws hoặc wss)
graphql-ws-protocol = Giao thức
graphql-ws-protocol-auto = Tự động
graphql-ws-protocol-transport-ws = graphql-transport-ws
graphql-ws-protocol-legacy = graphql-ws (cũ)
graphql-ws-protocol-hint = graphql-ws là giao thức subscriptions-transport-ws cũ; graphql-transport-ws là giao thức của thư viện graphql-ws
graphql-ws-init = Payload khởi tạo
# $json là object Biến trên một dòng.
graphql-foot-variables = Biến: { $json }
graphql-docs-load = Tải schema
graphql-docs-refetch = Tải lại schema
graphql-docs-caption = Đã tải schema { $time } · { $types } kiểu
graphql-docs-source = Từ introspection · { $types } kiểu
graphql-docs-search = Tìm trong schema
graphql-docs-empty = Chưa tải schema
graphql-docs-no-results = Không có kết quả

realtime-kind-websocket = WebSocket
realtime-kind-sse = SSE
realtime-kind-mqtt = MQTT
realtime-kind-socketio = Socket.IO
realtime-status-live = Đang hoạt động
realtime-status-connecting = Đang kết nối
realtime-status-closed = Đã đóng
realtime-connect = Kết nối
realtime-disconnect = Ngắt kết nối
realtime-summary = Đã kết nối { $duration } · { $count } message
realtime-config-toggle = Header, Auth, Cài đặt
realtime-log-label = Message
realtime-log-filter = Lọc message
realtime-log-all = Tất cả
realtime-log-sent = Đã gửi
realtime-log-received = Đã nhận
realtime-log-clear = Xoá
realtime-log-col-time = Thời gian
realtime-log-col-message = Message
realtime-log-col-size = Kích thước
# $agreed là yes khi server đồng ý một subprotocol ($protocol), ngược lại là no.
realtime-log-open = { $agreed ->
        [yes] Đã kết nối · subprotocol { $protocol }
       *[no] Đã kết nối
    }
realtime-log-closed = Đã đóng { $code } { $reason }
realtime-log-reconnect = Đang kết nối lại (lần { $attempt })
# $id là id ack của Socket.IO.
realtime-log-ack = ack { $id }
# $namespace là namespace Socket.IO, $sid là session id server cấp.
realtime-log-sio-open = { $namespace } · sid { $sid }
realtime-composer-text = Văn bản
realtime-composer-json = JSON
realtime-composer-binary = Nhị phân
realtime-composer-saved = Message đã lưu
realtime-composer-save = Lưu message hiện tại…
realtime-composer-send = Gửi
realtime-detail-title = Message
realtime-connection-title = Kết nối
realtime-connection-subprotocol = Subprotocol
realtime-connection-auth = Auth
# $owner là một trong realtime-connection-auth-owner-*.
realtime-connection-auth-source = { $type } · { $owner }
realtime-connection-auth-owner-request = request
realtime-connection-auth-owner-folder = từ thư mục
realtime-connection-auth-owner-collection = từ collection
realtime-connection-ping = Ping mỗi
realtime-connection-ping-unit = giây
realtime-connection-reconnect = Tự kết nối lại

sio-path = Đường dẫn
sio-namespace = Không gian tên
sio-sid = Session ID
sio-auth = Payload xác thực
sio-event = Sự kiện
sio-event-placeholder = Tên sự kiện
sio-args = Tham số (mảng JSON)
sio-ack = Chờ xác nhận
sio-listeners = Lắng nghe
sio-listener-add = Thêm sự kiện lắng nghe
