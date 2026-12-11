# Export: hộp thoại code snippet và xuất collection.

export-snippet-title = Request dạng code
export-snippet-languages = Ngôn ngữ
export-snippet-secret-note = Auth hiện là *** và biến bí mật giữ nguyên dạng tham chiếu.
export-lang-curl = cURL
export-lang-httpie = HTTPie
export-lang-wget = wget
export-lang-rust-reqwest = Rust
export-lang-js-fetch = JavaScript
export-lang-python-requests = Python
export-lang-go-nethttp = Go
export-lang-php = PHP
export-lang-java = Java
export-lang-csharp = C#
export-lang-swift = Swift
export-lang-kotlin = Kotlin
export-copy = Sao chép
export-snippet-done = Xong
export-copied = Đã sao chép vào clipboard
export-warnings-title = Cảnh báo
export-done =
    { $warnings ->
        [0] Đã xuất { $format }
       *[other] Đã xuất { $format } · { $warnings } cảnh báo
    }
export-format-postman = Postman Collection v2.1
export-format-openapi3 = OpenAPI 3
export-format-har = HAR
# Một mục của menu "Xuất dạng": tên định dạng, kết thúc bằng dấu ba chấm (sau đó là hộp lưu).
export-menu-format = { $format }…
export-lang-tag-curl = shell
export-lang-tag-httpie = shell
export-lang-tag-wget = shell
export-lang-tag-rust-reqwest = reqwest
export-lang-tag-js-fetch = fetch
export-lang-tag-python-requests = requests
export-lang-tag-go-nethttp = net/http
export-lang-tag-php = curl
export-lang-tag-java = HttpClient
export-lang-tag-csharp = HttpClient
export-lang-tag-swift = URLSession
export-lang-tag-kotlin = OkHttp
export-snippet-current = { $lang } · { $tag }
export-snippet-request = { $method } { $name } · { $env }
export-snippet-no-env = Không có environment
export-snippet-resolve = Thay giá trị biến
