# Response viewer: status line, body views, search, headers and cookies.

viewer-time = Total time
viewer-size = Body size
viewer-size-wire = Body size ({ $size } received compressed)
viewer-pane = Response
viewer-none-title = No response yet
viewer-sections = Response sections
viewer-explain = Explain
viewer-section-body = Body
viewer-section-headers = Headers
viewer-section-cookies = Cookies
viewer-section-sent = Sent
viewer-section-timeline = Timeline
viewer-section-tests = Tests
viewer-modes = View as
viewer-actions = Response actions
viewer-mode-pretty = Pretty
viewer-mode-raw = Raw
viewer-mode-preview = Preview
viewer-mode-hex = Hex
viewer-paged = Large body ({ $size }), shown page by page
viewer-paged-hint = Bodies over the display limit in Settings skip the JSON tree and load only what is on screen.
viewer-empty = This response has no body.
viewer-loading = Loading…
viewer-fold = Collapse
viewer-unfold = Expand
viewer-search = Find ({ $combo })
viewer-search-placeholder = Find in body
viewer-search-regex = Regular expression
viewer-search-case = Match case
viewer-search-case-glyph = Aa
viewer-search-count = { $current } of { $total }
viewer-search-prev = Previous match
viewer-search-next = Next match
viewer-search-done = Done
viewer-menu-find = Find in body
viewer-wrap = Wrap lines
viewer-copy = Copy body
viewer-copied = Body copied to the clipboard
viewer-save = Save body to a file
viewer-share = Share
viewer-share-curl = Copy as cURL
viewer-share-copy = Copy response
viewer-share-save = Save response…
viewer-share-snippet = Code snippet…
viewer-saved = Saved { $size } to { $path }
viewer-preview-title = Response preview
viewer-header-name = Name
viewer-header-value = Value
viewer-headers-empty = No headers.
viewer-cookie-name = Name
viewer-cookie-value = Value
viewer-cookie-domain = Domain
viewer-cookie-path = Path
viewer-cookie-expires = Expires
viewer-cookie-http-only = HttpOnly
viewer-cookie-secure = Secure
viewer-cookie-same-site = SameSite
viewer-cookies-empty = No cookies set by this response.
viewer-cookie-session = Session
viewer-cookies-manage = Manage all cookies…
viewer-example-badge = Example
viewer-save-example = Save as example
viewer-filter = Filter the response
viewer-filter-placeholder = $.json  or  jq
viewer-filter-result = Filter result
viewer-filter-count = { $count ->
    [one] { $count } line
   *[other] { $count } lines
    }
viewer-transform-running = Running…
viewer-transform-cancel = Cancel
viewer-compare = Compare with
viewer-compare-none = No comparison
viewer-compare-previous = Previous response
viewer-compare-previous-none = This tab has no earlier successful response to compare with
viewer-compare-example = Example: { $name }
viewer-diff = Differences
viewer-diff-summary = { $added } added, { $removed } removed
viewer-diff-added = +{ $count }
viewer-diff-removed = −{ $count }
viewer-diff-counting = Counting changes…
viewer-diff-empty = No differences
viewer-warnings = Warnings
# Where a warning sits: `viewer-warning-field-<engine field label, . → ->`.
viewer-warning-field-url = URL
viewer-warning-field-body = Body
viewer-warning-field-binary-path = Binary file path
viewer-warning-field-param-key = Query parameter key
viewer-warning-field-param-value = Query parameter value
viewer-warning-field-header-name = Header name
viewer-warning-field-header-value = Header value
viewer-warning-field-form-key = Form key
viewer-warning-field-form-value = Form value
viewer-warning-field-multipart-key = Multipart key
viewer-warning-field-multipart-value = Multipart value
viewer-warning-field-multipart-path = Multipart file path

# Stored sends (History)
viewer-history-badge = History
viewer-history-truncated = Truncated
viewer-history-truncated-hint = The body was cut when it was stored, so only its start is shown
viewer-history-today = Today { $time }
viewer-history-yesterday = Yesterday { $time }
viewer-history-choice = { $when } · { $status }
viewer-history-compare = Compare
viewer-history-compare-with = with
viewer-history-compare-a = First response
viewer-history-compare-b = Second response
viewer-history-tag-a = A
viewer-history-tag-b = B
viewer-history-part = Part to compare
viewer-history-part-body = Body
viewer-history-part-headers = Headers
viewer-history-layout = Layout
viewer-history-layout-unified = Unified
viewer-history-layout-split = Side by Side
viewer-history-side-old = Older response
viewer-history-side-new = Newer response
viewer-history-compare-hint = Full-text search covers URL, headers and body of every request in this workspace
viewer-history-compare-empty = This request has no other stored response to compare with

# Response Tests tab: pm.test results and assertion rows.
tests-col-result = Result
tests-col-test = Test
tests-col-source = Source
tests-col-time = Time
tests-source-script = Script
tests-source-assertion = Assertion
tests-passed = Passed
tests-failed = Failed
tests-time = { $ms } ms
tests-empty = No tests ran for this response.
tests-skipped = { $count ->
    [one] { $count } script was skipped because this workspace is not trusted.
   *[other] { $count } scripts were skipped because this workspace is not trusted.
    }
