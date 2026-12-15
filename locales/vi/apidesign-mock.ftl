# Cửa sổ API Design: danh sách Máy chủ mock ở thanh bên và thanh mock của spec đang mở (công tắc,
# địa chỉ, nguồn trả lời, độ trễ và tỉ lệ lỗi).

apidesign-mock-servers = Máy chủ mock
apidesign-mock-port = :{ $port }
apidesign-mock-stopped = đã dừng
apidesign-mock-start = Bật
apidesign-mock-stop = Dừng
apidesign-mock-delete = Xoá
apidesign-mock-server = Máy chủ mock
apidesign-mock-toggle = Máy chủ mock cho { $name }
apidesign-mock-source = { $examples ->
    [0] từ spec
   *[other] từ spec + { $examples } ví dụ đã lưu
  }
apidesign-mock-latency = Độ trễ
apidesign-mock-ms = ms
apidesign-mock-error-rate = Tỉ lệ lỗi
apidesign-mock-percent = %
apidesign-mock-invalid-latency = Nhập số nguyên từ 0 đến 60000
apidesign-mock-invalid-error-rate = Nhập số từ 0 đến 100
