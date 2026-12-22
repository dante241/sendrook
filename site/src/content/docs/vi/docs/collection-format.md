---
title: Định dạng collection
description: Cách Sendrook lưu một workspace trên đĩa, từng file một, để bạn xem lại trong Git hoặc tự viết tay.
sidebar:
  order: 3
---

Workspace là một thư mục bình thường chứa các file YAML: mỗi request một file, mỗi collection hay folder một thư mục. Không có cơ sở dữ liệu, không cần bước xuất. Commit thư mục vào Git, sửa một request là sửa đúng một file.

## Cấu trúc

```text
my-api/
  sendrook.yaml                 # id, tên, format_version, cài đặt, thứ tự collection
  collections/
    users-service/
      _collection.yaml          # auth, script, biến của collection, thứ tự các mục con
      auth/
        _folder.yaml            # auth, script của folder, thứ tự các mục con
        login.req.yaml
      list-users.req.yaml
  environments/
    dev.env.yaml
    prod.env.yaml
  .sendrook/                    # chỉ thuộc máy này, nằm trong .gitignore
    local.yaml                  # environment đang chọn, tab đang mở, giá trị biến riêng
```

| File | Nội dung |
|---|---|
| `sendrook.yaml` | File khai báo workspace: id, tên, `format_version`, biến global, cài đặt và thứ tự các collection. |
| `collections/<tên>/_collection.yaml` | Một collection: id, tên, auth, script, biến, header và `order:` của các mục con. |
| `<folder>/_folder.yaml` | Một folder trong collection, cùng các trường như collection. |
| `<request>.req.yaml` | Một request: method, URL, header, body, auth, script, assertion và cài đặt. |
| `environments/<tên>.env.yaml` | Một environment: id, tên và các biến của nó. |
| `.env` | Các cặp `KEY=value` tuỳ chọn, đọc qua `{{process.env.KEY}}`. Nằm trong `.gitignore`. |
| `.sendrook/local.yaml` | Trạng thái riêng của máy này: environment đang chọn, tab đang mở và giá trị biến của riêng bạn. Nằm trong `.gitignore`. |

`sendrook init` và ứng dụng tự thêm `.sendrook/` và `.env` vào `.gitignore` của workspace.

## Request

Mỗi request là một file `.req.yaml`. Request dưới đây lấy từ workspace tự kiểm thử trong kho mã Sendrook:

```yaml
id: 01M9PBBEVBMXEKCGCQ3V7Z61P6
name: Health
method: GET
url: '{{baseUrl}}/health'
assertions:
- target:
    kind: status
  op: eq
  expected: '200'
```

Mỗi mục có một `id` (dạng ULID) giữ nguyên khi bạn đổi tên hay di chuyển nó. `{{baseUrl}}` là một biến. Biến đến từ workspace, collection, các folder và environment đang chọn; folder ghi đè collection, còn environment ghi đè tất cả.

Các cài đặt như `timeout_ms`, `follow_redirects`, `verify_tls` hay `proxy` có thể đặt ở workspace, collection, folder hoặc request. Cài đặt ở gần request nhất được dùng.

## Thứ tự và tên file

- Folder là một thư mục kèm file `_folder.yaml`. Thứ tự các mục con nằm trong danh sách `order:` của file đó, nên kéo thả một request sang vị trí mới chỉ đổi đúng một file. File không có trong `order:` xếp sau các mục đã liệt kê, theo thứ tự tên.
- Tên file là slug của tên hiển thị: `List users` thành `list-users.req.yaml`. Khi hai mục trong cùng folder ra cùng một slug, mục thứ hai được thêm hậu tố `-2` (`list-users-2.req.yaml`).
- Đổi tên request là đổi tên file, nên Git thấy đó là một lần di chuyển.

## Bí mật

Biến đánh dấu bí mật giữ giá trị trong keychain của hệ điều hành; file YAML chỉ ghi `value: ''`. Máy không có keychain thì giá trị được lưu trong file mã hoá `.sendrook/secrets.age`. Giá trị bí mật lỡ gõ thẳng vào YAML sẽ bị bỏ qua kèm cảnh báo.

## Cách ghi file

Sendrook luôn ghi file theo cùng một cách: thứ tự key cố định, xuống dòng LF, UTF-8, có dòng trống cuối file và chuỗi nhiều dòng dùng khối `|`. Mở rồi lưu workspace mà không sửa gì thì mọi file giữ nguyên từng byte. Mỗi lần ghi đi vào một file tạm rồi mới đổi tên, nên không bao giờ có file ghi dở.

Khi một file đổi từ bên ngoài, ví dụ sau `git pull`, ứng dụng tải lại file đó. Nếu request ấy đang có thay đổi chưa lưu, ứng dụng hỏi bạn muốn giữ bản nào.

## Phiên bản định dạng

`sendrook.yaml` có trường `format_version`. Workspace mới bắt đầu ở `format_version: 1`, và số này chỉ tăng khi bạn lưu thứ gì đó cần định dạng mới hơn, ví dụ request gRPC hay MQTT. Bản phát hành này đọc và ghi tới `format_version: 11`.

Bản nào cũng đọc được mọi phiên bản cũ hơn. Workspace do một bản Sendrook mới hơn lưu, với phiên bản cao hơn mức bản này biết, sẽ mở ở chế độ chỉ đọc kèm cảnh báo, và không có gì bị ghi đè lên nó.
