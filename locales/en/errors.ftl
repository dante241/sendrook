# Error and warning sentences; the key is the code with `.` turned into `-`.

http-invalid_url = Invalid URL { $url }: { $reason }
http-invalid_request = Invalid request: { $reason }
http-read_file = Cannot read { $path }: { $message }
http-dns = Cannot resolve host { $host }: { $message }
http-connect = Cannot connect to { $addr }: { $message }
http-tls = TLS error: { $message }
http-timeout = No response within { $ms } ms
http-io = Network error: { $message }
http-protocol = HTTP protocol error: { $message }
http-too_many_redirects = Stopped after { $max } redirects
http-proxy = Proxy error: { $message }
http-body = Cannot read the request body: { $message }

workspace-parse = { $path } line { $line }, column { $column }: { $message }
workspace-io = Cannot access { $path }: { $message }
workspace-format_too_new = Workspace format version { $found } is newer than the supported version { $supported }; it is opened read-only
workspace-not_found = { $path } does not exist
workspace-serialize = Cannot save { $path }: { $message }
workspace-path_outside = { $path } is outside the workspace
workspace-read_only = The workspace is read-only
workspace-order_missing_file = { $path }: order entry { $entry } has no file
workspace-duplicate_id = { $path }: duplicate id { $id }, file ignored

import-curl_not_curl = This is not a curl command
import-curl_syntax = curl command syntax error at position { $position }
import-curl_missing_url = The curl command has no URL
import-curl_unsupported_option = curl option { $option } at position { $position } is not supported and was ignored

format-json_invalid = Invalid JSON at line { $line }, column { $column }
format-xml_invalid = Invalid XML at line { $line }, column { $column }

request-path_param_empty = Path parameter { $name } is empty

engine-not_found = Item { $id } not found
engine-no_workspace = No workspace is open
engine-blocking_in_async = Blocking call made from async code
engine-runtime = Runtime error: { $message }
engine-internal = Internal error: { $message }
engine-invalid_move = This item cannot be moved there
engine-undo_expired = There is nothing left to undo
engine-no_response = This tab has no response
engine-bad_regex = Invalid regular expression: { $reason }
engine-settings_parse = Invalid settings file { $path } at line { $line }, column { $column }
engine-invalid_tab = Invalid tab { $tab }
