# Bảng Trợ lý: nhà cung cấp, trạng thái chưa thiết lập, ô soạn câu hỏi, bản xem trước nội dung gửi đi, câu trả lời và các thẻ.

assistant-title = Trợ lý
assistant-provider-label = Nhà cung cấp
assistant-provider-gateway = Cổng gateway · { $host }
assistant-provider-anthropic = Claude · key của bạn
assistant-provider-openai = Tương thích OpenAI · key của bạn
assistant-provider-ollama = Mô hình cục bộ (Ollama)
assistant-provider-off = Tắt
assistant-question-label = Câu hỏi
assistant-question-placeholder = Hỏi về request hoặc response này…
assistant-include-body = Gửi kèm body của response
assistant-review = Xem lại rồi gửi
assistant-send = Gửi
assistant-cancel = Huỷ
assistant-stop = Dừng
assistant-preview-before = Nội dung sẽ gửi tới { $provider }
assistant-preview-after = Nội dung đã gửi tới { $provider }
assistant-preview-caption = Secret và thông tin xác thực đã được che. Không gì được gửi cho tới khi bạn bấm Gửi.
assistant-preview-masked = Đã che { $count } giá trị.
assistant-preview-show-json = Xem JSON của request
assistant-preview-endpoint = Điểm cuối
assistant-preview-model = Mô hình
assistant-preview-headers = Các header
assistant-preview-details = Chi tiết request
assistant-add-request = Thêm vào request
assistant-copy = Sao chép
assistant-open-draft = Mở thành bản nháp
assistant-add-tests = Thêm vào test
assistant-off-title = Trợ lý đang tắt
assistant-off-body = Không có máy chủ Sendrook; dữ liệu của bạn đi thẳng tới nhà cung cấp, và chỉ khi bạn bấm Gửi.
assistant-no-key-title = Chưa có API key cho { $provider }
assistant-setup = Thiết lập trong Cài đặt…
assistant-explain-question = Giải thích lỗi này
assistant-check-pass = Đạt
assistant-check-fail = Không đạt
assistant-check-none = Chưa đánh giá
assistant-col-target = Đối tượng
assistant-col-op = Phép kiểm
assistant-col-expected = Giá trị mong đợi

# Tên nhà cung cấp trong câu ({ $provider }).
assistant-name-gateway = cổng gateway
assistant-name-anthropic = mô hình Claude
assistant-name-openai = dịch vụ OpenAI
assistant-name-ollama = Ollama cục bộ

# Thẻ MCP server dưới bảng: địa chỉ, trạng thái, gợi ý ({ $port } là chuỗi, không dấu phân cách).
assistant-mcp-title = MCP server
assistant-mcp-address = 127.0.0.1:{ $port } · chỉ workspace đã tin cậy
assistant-mcp-off = Tắt
assistant-mcp-off-hint = Ứng dụng AI không kết nối được Sendrook
assistant-mcp-idle = Chưa có client nào kết nối
assistant-mcp-hint = Luôn hỏi bạn trước khi gửi request
assistant-mcp-connected = Đã kết nối: { $client }
assistant-mcp-activity = Hoạt động…

# Bảng hoạt động của MCP server.
assistant-mcp-activity-title = Hoạt động MCP
assistant-mcp-activity-empty = Chưa có lần gọi nào
assistant-mcp-activity-done = Xong
assistant-mcp-col-time = Thời gian
assistant-mcp-col-client = Ứng dụng
assistant-mcp-col-tool = Công cụ
assistant-mcp-col-workspace = Không gian làm việc
assistant-mcp-col-request = Yêu cầu
assistant-mcp-col-outcome = Kết quả
assistant-mcp-col-status = Mã trạng thái
assistant-mcp-col-ms = ms
assistant-mcp-outcome =
    { $outcome ->
        [ok] Thành công
        [denied] Bị từ chối
        [timeout] Hết thời gian
        [cancelled] Đã huỷ
       *[error] Lỗi
    }

# Câu hỏi xin phép của MCP server trước khi gửi.
assistant-mcp-ask-title = { $client } muốn gửi một request
assistant-mcp-ask-workspace = Không gian làm việc: { $workspace }
assistant-mcp-ask-environment = Môi trường: { $environment }
assistant-mcp-ask-unsaved = Có thay đổi chưa lưu
assistant-mcp-ask-allow = Cho phép
assistant-mcp-ask-deny = Từ chối

# MCP server notification when no window is focused.
assistant-mcp-notify-title = Sendrook
assistant-mcp-notify-body = { $client } muốn gửi { $request }

# Agent mode.
assistant-agent-client = Trợ lý Sendrook
assistant-agent-toggle = Agent
assistant-agent-toggle-tooltip = Cho trợ lý dùng công cụ của workspace
assistant-agent-new = Cuộc trò chuyện mới
assistant-agent-continue = Tiếp tục
assistant-agent-review-title = Gửi kết quả công cụ tới { $provider }
assistant-agent-step-list_workspaces = Đã liệt kê workspace
assistant-agent-step-list_collections = Đã liệt kê request trong { $workspace }
assistant-agent-step-get_request = Đã đọc { $request }
assistant-agent-step-send_request = Đã gửi { $request } → { $status }
assistant-agent-step-running = Đang chạy…
assistant-agent-waiting-allow = Đang chờ bạn trả lời…
assistant-agent-step-denied = Bạn đã từ chối
assistant-agent-step-cancelled = Đã dừng
assistant-agent-details = Chi tiết
assistant-agent-step-unknown_tool = Công cụ không tồn tại: { $tool }
assistant-agent-step-invalid_params = Dữ liệu cho công cụ không hợp lệ: { $message }
