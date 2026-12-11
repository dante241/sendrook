# Export: the code snippet dialog and collection export.

export-snippet-title = Request as code
export-snippet-languages = Language
export-snippet-secret-note = Auth shows as *** and secret variables stay as references.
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
export-copy = Copy
export-snippet-done = Done
export-copied = Copied to clipboard
export-warnings-title = Warnings
export-done =
    { $warnings ->
        [0] Exported { $format }
        [one] Exported { $format } · { $warnings } warning
       *[other] Exported { $format } · { $warnings } warnings
    }
export-format-postman = Postman Collection v2.1
export-format-openapi3 = OpenAPI 3
export-format-har = HAR
# An entry of the "Export as" menus: the format name, ending with an ellipsis (a save dialog follows).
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
export-snippet-no-env = No environment
export-snippet-resolve = Resolve variables
