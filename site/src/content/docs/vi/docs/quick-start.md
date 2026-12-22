---
title: Bắt đầu nhanh
description: Cài Sendrook, tạo workspace, gửi request đầu tiên và chạy cả collection bằng dòng lệnh.
sidebar:
  order: 1
---

Workspace của Sendrook là một thư mục chứa các file YAML. Ứng dụng trên máy tính và lệnh `sendrook` đọc, ghi cùng những file đó, nên các bước dưới đây dùng được như nhau trong terminal, trong CI và trong ứng dụng.

## 1. Cài đặt

Tải ứng dụng, CLI hoặc cả hai ở trang [Tải về](/vi/download/). Trên macOS và Linux x86_64, bạn cũng có thể cài CLI bằng Homebrew:

```sh
brew install dante241/tap/sendrook
```

Kiểm tra lệnh đã có trong `PATH`:

```sh
sendrook --version
```

## 2. Tạo workspace

```sh
sendrook init my-api --name "My API"
```

Lệnh này tạo thư mục `my-api` gồm file khai báo `sendrook.yaml` và một `.gitignore` để trạng thái cục bộ và bí mật trong `.env` không lọt vào Git. Bạn cũng có thể mở thư mục này bằng ứng dụng: request tạo trong ứng dụng được lưu thành file theo đúng cấu trúc đó.

## 3. Thêm và gửi request

Collection là một thư mục trong `collections/` có file `_collection.yaml`; mỗi request là một file `.req.yaml`. Tạo `my-api/collections/demo/_collection.yaml`:

```yaml
id: 01JC0000000000000000000001
name: Demo
```

và `my-api/collections/demo/ping.req.yaml`:

```yaml
id: 01JC0000000000000000000002
name: Ping
method: GET
url: https://example.com/
assertions:
- target:
    kind: status
  op: eq
  expected: '200'
```

Mỗi mục cần một `id` riêng (dạng ULID). Ứng dụng tự sinh `id`; khi viết file bằng tay, bạn dùng ULID nào cũng được, miễn không trùng.

Gửi request, in dòng trạng thái và header trước phần body:

```sh
sendrook send my-api/collections/demo/ping.req.yaml -i
```

`send` thoát với mã `0` khi nhận được phản hồi, bất kể mã HTTP là gì, và `1` khi có lỗi như không phân giải được tên miền hay hết thời gian chờ.

## 4. Chạy collection

```sh
sendrook run my-api
```

`run` gửi lần lượt mọi request trong workspace, in mỗi request một dòng kèm kết quả test, rồi in phần tổng kết:

```text
Ping  GET 200 OK  147 ms
[test] pass Status == 200
1 request: 1 passed, 0 failed, 0 errors, 0 skipped; 1 test, 0 failed; 149 ms
```

Mã thoát là `0` khi mọi thứ đều đạt, `1` khi chỉ có test hỏng và `2` khi gặp lỗi khác, nên job CI tự báo đỏ mà không cần thêm gì. Thêm `--reporter junit` để ghi báo cáo JUnit cho CI hiển thị.

## Tiếp theo

- [CLI](/vi/docs/cli/): mọi lệnh và cờ.
- [Định dạng collection](/vi/docs/collection-format/): các file của một workspace, để bạn xem thay đổi trong Git hoặc tự viết request bằng tay.
