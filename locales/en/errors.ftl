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
http-pac = Proxy auto-config error: { $message }
http-proxy_auth = The proxy rejected the credentials (407)

workspace-parse = { $path } line { $line }, column { $column }: { $message }
workspace-io = Cannot access { $path }: { $message }
workspace-format_too_new = Workspace format version { $found } is newer than the supported version { $supported }; it is opened read-only
workspace-not_found = { $path } does not exist
workspace-in_use = { $path } is open in a window; close it first
workspace-not_recent = { $path } is not in the recent workspaces
workspace-move_target_exists = { $path } already exists
workspace-invalid_name = The workspace name cannot be empty, and as a folder name it cannot hold / or \ or be . or ..
workspace-git_failed = The workspace was created, but git { $step } failed: { $reason }
workspace-git_not_empty = The workspace was created without a Git repository: { $path } already held files
workspace-git_inside_repo = The workspace was created without a new Git repository: { $path } is already inside one
workspace-serialize = Cannot save { $path }: { $message }
workspace-path_outside = { $path } is outside the workspace folder
workspace-read_only = The workspace is read-only
workspace-order_missing_file = { $path }: order entry { $entry } has no file
workspace-duplicate_id = { $path }: duplicate id { $id }, file ignored

import-curl_not_curl = This is not a curl command
import-curl_syntax = curl command syntax error at position { $position }
import-curl_missing_url = The curl command has no URL
import-curl_unsupported_option = curl option { $option } at position { $position } is not supported and was ignored
import-unknown_format = The format of this file is not recognized
import-empty = There is nothing to import
import-json = Invalid JSON at line { $line }, column { $column }
import-yaml = Invalid YAML at line { $line }, column { $column }
import-unsupported_version = { $format } version { $version } is not supported
import-invalid = Invalid import at { $location }: { $reason }
import-too_large = The file is larger than { $limit } bytes
import-unreadable = Cannot read { $path }
import-preview_expired = The import preview expired; preview the file again
import-too_many_files = There are more than { $limit } files to import
import-batch_too_large = The files to import are larger than { $limit } bytes together
import-no_sources = Nothing to import
import-nothing_selected = Select at least one item to import
import-unknown_item = Item { $key } is not in the import preview; preview again
import-auth_unsupported = { $location }: Auth “{ $kind }” isn’t supported, set to No Auth
import-auth_param_unmapped = { $location }: OAuth2 parameter { $key } is not supported and was ignored
import-script_kept = { $location }: scripts were kept but are not run
import-graphql_as_raw = { $location }: the GraphQL body was imported as raw text
import-file_outside_workspace = { $location }: file { $path } is outside the workspace
import-body_disabled = { $location }: the disabled body was not imported
import-resource_skipped = { $location }: { $kind } is not supported and was skipped
import-template_tag = { $location }: template tag { $tag } was kept as text
import-var_flattened = { $location }: variable { $key } was flattened
import-ref_cycle = { $location }: circular reference { $ref }
import-external_ref = { $location }: external reference { $ref } was not followed
import-server_ignored = { $location }: server { $url } was ignored
import-example_truncated = { $location }: the generated example was too large and was cut short
import-duplicate_id = { $location }: id { $id } is used more than once; the duplicate was skipped
import-parent_cycle = { $location }: { $id } is part of a parent cycle and was skipped
import-too_deep = { $location }: folders nested deeper than { $limit } levels were skipped
import-env_renamed = Environment “{ $from }” exists, renamed to “{ $to }”
import-global_exists = Global variable { $key } already exists and was kept
import-bru_syntax = Invalid .bru syntax at line { $line } { $file }
import-block_kept = { $location }: block { $block } is not supported; it was kept but has no effect
import-bruno_secret_empty = { $location }: secret variable { $key } was imported empty; Bruno does not export secret values
import-file_skipped = { $file } was skipped ({ $reason ->
        [empty] empty file
        [not_bru] not a .bru file
        [symlink] symbolic link
        [not_regular] not a regular file
        [unreadable] could not be read
       *[unknown_format] format not recognized
    })
import-credential_masked = { $location }: the value of header { $header } was replaced with a placeholder
import-har_pseudo_headers = { $location }: { $count } HTTP/2 pseudo-headers were left out
import-har_file_part = { $location }: a file in the form body was not captured and was left out
import-swagger_form_file = { $location }: Swagger formData file field mapped to multipart

export-not_a_request = Only a request can be exported as code
export-not_a_container = Only a collection or folder can be exported
export-not_an_item = { $path } is not a request, folder or collection
export-write = Cannot write { $path }
export-credential_masked = { $location }: a credential was replaced with a placeholder
export-header_unsupported = { $lang }: header { $name } cannot be expressed and was skipped
export-setting_unsupported = { $lang }: setting { $setting } cannot be expressed and was skipped
export-auth_unsupported = { $lang }: { $auth } authentication cannot be expressed and was skipped
export-example_body_skipped = { $location }: the example body was not exported
export-field_dropped = { $location }: { $format ->
        [har] HAR 1.2
        [openapi3] OpenAPI 3
       *[postman] Postman
    } has no place for this and it was left out
export-duplicate_operation = { $location }: { $method } { $path } is already exported by another request and was left out
export-file_content_skipped = { $location }: file contents are not exported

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
engine-console_missing = Console entry { $id } is no longer available
engine-console_limit = The selection is larger than { $limit } bytes; copy fewer entries

settings-stale_revision = Settings changed in another window; try again
settings-shortcut_invalid = The shortcut for { $command } is not valid
settings-shortcut_conflict = The shortcut for { $command } is already used by { $other }

window-transfer_failed = The tab cannot be moved to another window
window-transfer_expired = The tab transfer expired
window-tab_not_owned = This tab belongs to another window

response-invalid_json = The response is not valid JSON (line { $line }, column { $column })
response-invalid_filter = Invalid { $language } filter: { $reason }
response-filter_runtime = The filter failed: { $reason }
response-unsupported_body = This response body cannot be filtered or compared
response-snapshot_missing = This response is no longer available
response-document_missing = This result is no longer available
response-job_exists = This filter or comparison is already running

transform-timeout = The filter or comparison took too long and was stopped

example-not_found = Example { $id } not found
example-invalid_name = Invalid example name
example-asset_missing = Example file { $path } is missing
workspace-example_orphan = { $path }: example of a request that does not exist, ignored
workspace-example_asset_missing = { $path }: example body file is missing
# `target` is set only by the error of trashing a whole workspace (nothing is deleted then).
workspace-trash_unavailable = { $target ->
        [workspace] { $path }: the Trash is unavailable, so nothing was deleted
       *[other] { $path }: the Trash is unavailable, so the file was deleted permanently (Undo still works in this session)
    }

app-invalid_link = Only http and https links can be opened

template-prompt_required = Enter a value for: { $keys }
template-strict = { $count ->
        [one] { $count } template problem
       *[other] { $count } template problems
    }; strict mode does not send
template-chain_ambiguous = More than one request is named { $ref }
template-chain_cycle = Requests depend on each other: { $path }
template-chain_failed = Sending { $ref } failed ({ $code })
template-undefined = Variable { $name } is not defined
template-unknown_dynamic = Unknown dynamic variable { $name }
template-recursion = Variable { $name } nests too deeply or refers to itself
template-chain_unknown = No request named { $ref }
template-chain_no_response = { $ref } has no response yet
template-chain_no_match = Nothing in the response of { $ref } matches { $path }
template-chain_multiple = { $count } values in the response of { $ref } match { $path }; the variable is left unresolved
template-chain_not_json = The response of { $ref } is not JSON
template-invalid_response = { $name } is not a valid response(...) reference

env-not_found = Environment { $name } not found
env-ambiguous = More than one environment matches { $name }
env-duplicate_name = An environment named { $name } already exists
env-invalid_name = The environment name cannot be empty
env-variable_not_found = This environment has no variable { $name }
env-local_secret = { $name } is a secret: its value stays in the keychain, not in a local value

vars-stale_revision = The variables changed since they were read; reload and try again
# `line` is absent when the whole file is unreadable; any number matches a plural category,
# a missing arg matches none, so `none` (the default) is the no-line text.
vars-env_file_invalid = { $line ->
        [one] Cannot read the env file { $path }, line { $line }
        [other] Cannot read the env file { $path }, line { $line }
       *[none] Cannot read the env file { $path }
    }
vars-env_line_invalid = { $path } line { $line }: invalid line, ignored
vars-env_file_unreadable = { $path }: cannot read as UTF-8 text, ignored
vars-secret_unavailable = Secret { $name } is unavailable: no secret store; the variable is left unresolved
vars-secret_in_file = { $path }: secret { $name } has a value in the file; it is ignored and removed on the next save

secret-store_unavailable = No secret store is available
secret-locked = The secret store is locked; unlock it with its passphrase
secret-bad_passphrase = Wrong passphrase for the secret store
secret-backend = Secret store error: { $message }
secret-not_secret = { $key } is not a secret variable
secret-name_taken = A variable named { $name } already exists and is not secret
secret-span_invalid = The selection does not match the field text
secret-plaintext = Possible { $kind ->
        [aws_access_key] AWS access key
        [jwt] JWT
        [github_token] GitHub token
        [slack_token] Slack token
        [stripe_key] Stripe key
        [google_api_key] Google API key
        [private_key] private key
        [bearer] bearer token
        [sensitive_query] secret query parameter
        [sensitive_header] secret header
        [auth_field] auth secret
       *[other] secret
    } written in plain text; move it into a secret variable

auth-header_overridden = Your { $name } header is sent instead of the one the auth adds
response-not_decompressed = Decompressing is off: the { $encoding } body is shown as received
auth-oauth2_login_required = Sign in with OAuth 2.0 to get a token
auth-oauth2_token_failed = The OAuth 2.0 token request failed ({ $status }): { $error }
auth-oauth2_state_mismatch = The OAuth 2.0 sign-in answer does not match the request (state mismatch)
auth-oauth2_timeout = The OAuth 2.0 sign-in timed out
auth-oauth2_callback_unsupported = The OAuth 2.0 callback URL must be a loopback http URL
auth-oauth2_denied = The OAuth 2.0 sign-in was denied
auth-oauth2_expired = The OAuth 2.0 device code expired; start the sign-in again
auth-flow_unknown = This sign-in is no longer running
auth-digest_challenge_invalid = Invalid Digest challenge from the server: { $reason }
auth-jwt_key_invalid = Invalid JWT signing key: { $reason }
auth-jwt_claims_invalid = Invalid JWT claims: { $reason }
auth-sigv4_invalid = Invalid AWS Signature v4 settings: { $reason }
auth-oauth1_invalid = Invalid OAuth 1.0a settings: { $reason }
auth-unsupported = This auth type is not supported

cookies-stale_revision = The cookies changed since they were read; reload and try again
cookies-invalid_file = Invalid cookie file: { $reason }
history-unavailable = History is unavailable: { $reason }
history-too_new = The history database was written by a newer version of Sendrook (version { $found }, this version knows { $known })
history-io = The history database could not be read or written
history-not_found = The history entry { $id } no longer exists
history-parent_missing = The folder or collection { $id } to save into no longer exists
response-history_missing = The history entry { $id } of the compared response no longer exists
settings-invalid_history_limit = { $field } must be between { $min } and { $max }
settings-invalid_data_dir = { $path } cannot be used as the data folder ({ $reason })
settings-data_dir_unsaved = Save or discard { $count } unsaved requests first
history-write_failed = This send was not saved to history: { $reason }
history-masked_fields = Masked values were not restored: { $fields }
settings-data_dir_copy_failed = The data folder could not be moved, the old one is still in use: { $reason }
settings-data_dir_cleanup_failed = The data was moved, but the old folder { $path } could not be removed
settings-data_dir_unavailable = The data folder { $path } is unavailable, the default folder is in use
script-error = Script error in { $location }: { $message }
script-timeout = Script timed out after { $limit_ms } ms in { $location }
script-memory = Script ran out of memory ({ $limit_mb } MB) in { $location }
script-cancelled = The script in { $location } was cancelled
script-no_environment = No environment is selected, so the script in { $location } could not set an environment variable
script-skipped_untrusted = { $count ->
    [one] { $count } script was skipped because this workspace is not trusted
   *[other] { $count } scripts were skipped because this workspace is not trusted
    }
script-body_truncated = The script in { $location } saw only the first { $limit } bytes of the response body
script-logs_truncated = Console output of the script in { $location } was cut after { $limit } lines
workspace-trust_required = { $commands ->
    [0] { $total ->
        [one] { $name } has { $total } script; trust the workspace to run it
       *[other] { $name } has { $total } scripts; trust the workspace to run them
        }
   *[other] { $total ->
        [0] { $commands ->
            [one] { $name } has { $commands } local command; trust the workspace to run it
           *[other] { $name } has { $commands } local commands; trust the workspace to run them
            }
        [one] { $commands ->
            [one] { $name } has { $total } script and { $commands } local command; trust the workspace to run them
           *[other] { $name } has { $total } script and { $commands } local commands; trust the workspace to run them
            }
       *[other] { $commands ->
            [one] { $name } has { $total } scripts and { $commands } local command; trust the workspace to run them
           *[other] { $name } has { $total } scripts and { $commands } local commands; trust the workspace to run them
            }
        }
    }
workspace-script_kept = The Postman { $listen } script in { $location } is kept but does not run

run-data_unsupported = { $path }: data files must be .csv or .json, not .{ $extension }
run-data_io = Cannot read the data file { $path }: { $message }
run-data_invalid = { $path } line { $line }{ $column ->
    [one] , column { $column }
    [other] , column { $column }
   *[none] {""}
  }: { $message }
run-data_empty = The data file { $path } has no rows
run-folder_not_found = Folder { $name } is not in the run target
run-request_not_in_target = Request { $id } is not in the run target
run-not_a_target = { $path } is not a workspace, collection, folder or request
run-iterations_invalid = Iterations must be at least 1, not { $value }
run-busy = A run is already going in this window
run-no_report = There is no finished run to export
run-report_write = Cannot write the report { $path }: { $message }
assert-mismatch = Expected { $op } { $expected }, got { $actual }
assert-no_match = { $path } matched nothing in the response body
assert-header_missing = The response has no { $name } header
assert-not_a_number = { $value } is not a number
assert-invalid_regex = { $pattern } is not a valid regular expression
assert-schema_invalid = The response does not match the schema: { $errors }
assert-no_operation = The OpenAPI document has no response { $status } for { $method } { $path }
assert-spec_unsupported = This OpenAPI or JSON Schema version is not supported
assert-file = Cannot read the schema file { $path }
assert-body_too_large = The response body is too large to check
assert-not_json = The response body is not JSON
import-assertion_kept = { $location }: assertion operator { $operator } is not supported; the row was kept but has no effect
export-assertions_dropped = { $location }: assertions are not exported
load-invalid = Invalid load setting { $field }
load-cap_exceeded = The load setting { $field } is above its limit { $max }; use --no-limits to go higher
load-duration_invalid = Invalid duration { $value }; use a number with ms, s, m or h, such as 30s
load-threshold_invalid = Invalid threshold { $value }
report-unsupported = This report cannot be written as { $kind }
load-remote_target = The load test sends to { $host }, which is not this machine; only load test servers you own
load-scripts_skipped = Scripts do not run during a load test; assertions still run
load-busy = A load test is already going in this window
load-no_report = There is no finished load test to export
monitor-schedule_invalid = Invalid schedule { $value }; use 1 to 1440 minutes or a five-field cron expression
monitor-failed = { $has_environment ->
        [no] { $target }
       *[other] { $target } ({ $environment })
    } { $streak ->
        [one] failed { $streak } time
       *[other] failed { $streak } times in a row
    }: { $cause ->
        [tests_failed] { $failed_tests ->
            [one] { $failed_tests } test failed
           *[other] { $failed_tests } tests failed
        }
       *[other] { $cause }
    }
saved-name_required = Enter a name
saved-not_found = No saved item with id { $id }
run_history-not_found = No recorded run with id { $id }
graphql-variables_invalid = The GraphQL variables are not valid JSON (line { $line }, column { $column })
graphql-introspection_failed = Could not load the GraphQL schema ({ $status }): { $message }
graphql-schema_too_large = The GraphQL schema is { $bytes } bytes, above the limit of { $max }
ws-handshake_failed = The server refused the WebSocket connection (status { $status })
ws-accept_invalid = The server sent an invalid WebSocket accept key
ws-subprotocol_invalid = The server chose the subprotocol { $protocol }, which was not offered
ws-json_invalid = The message is not valid JSON (line { $line }, column { $column })
ws-binary_invalid = The binary message is not valid base64
ws-message_too_large = The message is { $bytes } bytes, above the limit of { $max }
sse-bad_response = Not an event stream (status { $status }, content type { $content_type })
sse-event_too_large = An event of { $bytes } bytes is above the limit of { $max }
session-busy = A connection is already open in this tab
session-not_open = No connection is open in this tab
session-receive_only = This connection only receives messages
session-close_code_invalid = { $code } is not a valid close code
session-message_not_found = Message { $seq } is no longer in the log
send-kind_unsupported = A { $kind } request cannot be sent this way
export-kind_unsupported = A { $kind } request cannot be exported this way
http-cancelled = The request was cancelled
session-post_skipped = Post-response scripts and assertions do not run for live connections
run-kind_skipped = A { $kind } request was skipped; runs send HTTP, GraphQL and SOAP requests only
export-kind_skipped = A { $kind } request was left out of the export
grpc-h2_required = The server does not speak HTTP/2, which gRPC needs
grpc-reflection_unavailable = The server does not offer reflection ({ $status }); add its .proto files instead
grpc-proto_not_found = The .proto file { $file } was not found
grpc-proto_invalid = { $file } line { $line }, column { $column }: { $message }
grpc-method_not_found = The method { $method } is not in the service list
grpc-message_invalid = The message is not valid (line { $line }, column { $column }): { $message }
grpc-metadata_invalid = The value of binary metadata { $name } is not valid base64
grpc-message_too_large = The message is { $bytes } bytes, above the limit of { $max }
grpc-compression_unsupported = The server sent a message compressed with { $encoding }, which is not supported
grpc-header_reserved = The header { $name } is set by gRPC; your value was not sent
grpc-auth_unsupported = { $type } auth does not work with gRPC; the call was sent without it
mcp-spawn_failed = Cannot start { $program }: { $reason }
mcp-server_exited = The MCP server exited (code { $code }): { $stderr }
mcp-http_status = The MCP server answered with HTTP status { $status }
mcp-rpc_error = The MCP server returned error { $code }: { $message }
mcp-arguments_invalid = The arguments are not valid JSON (line { $line }, column { $column })
mcp-timeout = The MCP server did not answer { $method } in time
mcp-version_unsupported = The MCP server speaks protocol version { $version }, which is not supported
mcp-message_too_large = The MCP message is { $bytes } bytes, above the limit of { $max }
mcp-call_missing = Choose a tool, resource or prompt to call
mcp-input_required = The server asked for more input; answer it in an MCP client that supports it
mcp-list_truncated = Only the first 1000 { $kind } entries are shown
import-grpc_proto_not_imported = The .proto files of a gRPC request were not imported; add them in the request
graphql-operation_not_found = The GraphQL document has no operation named { $name }
graphql-init_payload_invalid = The init payload is not a JSON object (at { $line }:{ $column })
graphql-ack_timeout = The server did not acknowledge the connection within { $ms } ms
graphql-subscription_rejected = The server rejected the subscription ({ $code }): { $reason }
graphql-subscription_error = The subscription failed: { $message }
sio-handshake_failed = The Socket.IO handshake failed with status { $status }
sio-open_invalid = The server did not send a valid Engine.IO open packet
sio-connect_error = The Socket.IO server refused the connection: { $message }
sio-connect_timeout = The Socket.IO server did not accept the connection within { $ms } ms
sio-ping_timeout = The Socket.IO server sent no ping for { $ms } ms
sio-packet_invalid = The server sent a packet that is not valid Socket.IO: { $preview }
sio-emit_invalid = { $reason ->
    [reserved] This event name is reserved by Socket.IO
    [not_array] The arguments must be a JSON array
    *[empty] Enter an event name
    }
sio-payload_too_large = The packet is { $bytes } bytes, above the server limit of { $max }
sio-auth_invalid = The auth payload is not a JSON object (at { $line }:{ $column })
session-cmd_unsupported = { $cmd ->
    [emit] This connection cannot emit Socket.IO events
    [publish] This connection cannot publish MQTT messages
    [subscribe] This connection cannot subscribe to MQTT topics
    [unsubscribe] This connection cannot unsubscribe from MQTT topics
    *[send] This connection does not send raw messages
    }
sio-ack_timeout = No ack for message { $id } arrived in time
import-value_coerced = A value at { $location } is not valid JSON and was kept as text
mqtt-connect_refused = The MQTT broker refused the connection ({ $code }: { $reason })
mqtt-connack_timeout = The MQTT broker did not accept the connection within { $ms } ms
mqtt-packet_invalid = The broker sent a packet that is not valid MQTT: { $preview }
mqtt-payload_too_large = The MQTT packet is { $bytes } bytes, above the limit of { $max }
mqtt-ping_timeout = The MQTT broker did not answer a ping within { $ms } ms
mqtt-topic_invalid = { $topic } is not a valid topic to publish to
mqtt-filter_invalid = { $filter } is not a valid topic filter
mqtt-qos_invalid = QoS { $qos } is not valid; use 0, 1 or 2
mqtt-client_id_required = MQTT 3.1.1 needs a client ID when clean session is off
mqtt-auth_unsupported = MQTT sends only Basic auth as user name and password; { $auth } auth was not sent
mqtt-version_fallback = The broker does not speak MQTT 5; connected with MQTT 3.1.1
mqtt-publish_lost = Message { $packet_id } was not acknowledged before the connection closed
soap-wsdl_invalid = The WSDL { $location } is not valid (at { $line }:{ $column }): { $message }
soap-wsdl_unsupported = The WSDL uses { $feature }, which is not supported
soap-wsdl_fetch_failed = Loading the WSDL { $location } failed with status { $status }
soap-wsdl_too_large = { $max ->
        [32] The WSDL imports { $bytes } documents, above the limit of { $max }
       *[other] The WSDL document is { $bytes } bytes, above the limit of { $max } bytes
    }
soap-wsdl_missing = Enter a WSDL URL or file first
soap-operation_not_found = The WSDL has no operation { $operation }
soap-no_soap_port = The WSDL has no SOAP port
soap-fault = SOAP fault { $code }: { $reason } { $detail }
spec-not_found = Spec { $path } was not found
spec-path_invalid = { $path } is not a file inside the specs folder
spec-exists = A spec named { $path } already exists
spec-changed_on_disk = { $path } changed on disk
spec-too_large = The spec is too large ({ $bytes } bytes, limit { $max })
spec-not_utf8 = { $path } is not UTF-8 text
spec-syntax = Syntax error at line { $line }, column { $column }
spec-not_openapi = Not an OpenAPI document
spec-version_unsupported = OpenAPI version { $version } is not supported
spec-sync_expired = The spec changed since the preview. Preview again.
spec-sync_stale = A request in the sync changed or moved since the preview. Preview again.
spec-sync_unknown_item = Unknown sync item { $key }
spec-nothing_selected = Nothing is selected to sync
spec-schema_required = Missing required field { $property }
spec-schema_unknown_field = Unknown field { $property }
spec-schema_type = Expected { $want }, found { $got }
spec-schema_enum = Value must be one of { $allowed }
spec-schema_empty = Must not be empty
spec-schema_pattern = Value does not match { $pattern }
spec-schema_format = Value is not a valid { $format }
spec-schema_invalid = Invalid value ({ $keyword })
spec-operation_no_responses = Operation must define at least one response
spec-ref_missing = Reference { $ref } does not resolve
spec-ref_cycle = Reference { $ref } loops back to itself
spec-ref_external = External reference { $ref } is not followed
spec-operation_id_duplicate = Operation ID { $id } is also used by { $first }
spec-path_param_undeclared = Path parameter { $param } is not declared in { $operation }
spec-path_param_unused = Parameter { $param } is not in the path of { $operation }
spec-path_param_not_required = Path parameter { $param } must be required
spec-path_param_empty = Path { $path } has an empty parameter
spec-path_ambiguous = Path { $path } is ambiguous with { $other }
spec-operation_no_success = { $operation } has no success response
spec-response_no_description = Response is missing a description
spec-summary_lowercase = Summary should start with a capital letter
spec-operation_id_missing = { $operation } has no operation ID
spec-tag_undefined = Tag { $tag } is not defined
spec-no_servers = No servers are defined
spec-component_unused = Component { $name } is never used
spec-path_trailing_slash = Path { $path } ends with a slash
spec-info_no_description = The API has no description
spec-sync_duplicate_link = { $operation } is linked from more than one request; only the first is synced
spec-sync_undo_stale = { $name } changed after the sync and was not restored
mock-port_in_use = Port { $port } is already in use
mock-bind_failed = Cannot listen on 127.0.0.1:{ $port }: { $message }
mock-not_found = Mock server { $id } was not found
mock-already_running = Mock server { $id } is already running
mock-invalid_knobs = Invalid { $field }: latency is 0 to 60000 ms, error rate 0 to 100 %
mock-example_skipped = Example { $name } was skipped: { $reason ->
        [too_large] its body is over 16 MiB
       *[unreadable] its body file cannot be read
    }
mock-no_response = No response of the operation matches the request
git-not_installed = Git is not installed. Install Git to use source control.
git-not_a_repo = This workspace is not in a Git repository.
git-command_failed = Git { $step } failed: { $message }
git-auth_failed = Git could not sign in to the remote: { $message }
git-no_upstream = Branch { $branch } has no upstream branch.
git-nothing_to_commit = Nothing is staged to commit.
git-empty_message = Write a commit message first.
git-identity_missing = Git does not know who you are. Set user.name and user.email in Git first.
git-cancelled = The Git operation was cancelled.
git-read_failed = Could not read the Git repository: { $message }
git-not_conflicted = { $path } has no merge conflict.
git-resolve_incomplete = Choose a side for every field first ({ $missing } left).
workspace-git_conflict = { $path } has Git conflict markers. Showing your side until the conflict is resolved.
color_theme-syntax = The theme file is not valid JSON (line { $line }, column { $column }).
color_theme-schema_unsupported = This theme file uses an unsupported format: { $schema }.
color_theme-name_missing = The theme file has no name.
color_theme-no_variant = The theme file has neither a light nor a dark version.
color_theme-too_large = The theme file is too large ({ $bytes } bytes, at most { $max }).
color_theme-not_found = Theme { $id } is not installed.
color_theme-builtin_readonly = Built-in themes cannot be removed.
color_theme-no_store = Themes cannot be installed: there is no settings folder.
color_theme-unknown_key = Unknown colour “{ $key }” in the { $variant } version was ignored.
color_theme-invalid_color = Colour “{ $key }” in the { $variant } version is not valid ({ $value }) and was ignored.
color_theme-invalid_font = Font “{ $key }” in the { $variant } version is not valid and was ignored.
color_theme-low_contrast = Text may be hard to read in the { $variant } version ({ $pair }, contrast { $ratio }:1).
color_theme-missing = The chosen theme { $id } is missing or invalid; Sendrook Default is used.
color_theme-file_skipped = Theme file { $file } could not be read and was skipped.
request_template-not_found = Template { $path } does not exist.
request_template-path_invalid = { $path } is not a template file in this workspace.
request_template-exists = A template named “{ $name }” already exists.
request_template-name_invalid = “{ $name }” cannot be used as a template name.
request_template-snippet_empty = Snippet “{ $name }” has no headers and no body.
request_template-not_request = { $path } is a snippet, not a request template.
request_template-no_headers = Snippet { $path } has no headers to insert.
request_template-parse = Template { $path } could not be read.
request_template-credential_dropped = The value of { $location } was left out of the template.
plugin-manifest_missing = No plugin manifest was found in { $file }.
plugin-manifest_invalid = The plugin manifest in { $file } is not valid ({ $reason }).
plugin-abi_unsupported = This plugin needs plugin interface version { $abi }, which this Sendrook does not support.
plugin-export_missing = The plugin does not provide { $export }.
plugin-import_unknown = The plugin asks for { $import }, which plugins cannot use.
plugin-invalid_module = The plugin file is not a valid WebAssembly module ({ $reason }).
plugin-path_unsafe = { $path } is a link or not a regular file and cannot be installed.
plugin-too_large = { $file } is too large ({ $bytes } bytes, at most { $max }).
plugin-exists = A plugin with id { $plugin } is already installed.
plugin-no_store = Plugins cannot be installed: there is no settings folder.
plugin-prefix_taken = Variable prefix { $prefix } is already used by plugin { $plugin }.
plugin-function_taken = Template function { $name } is already provided by plugin { $plugin }.
plugin-not_installed = Plugin { $plugin } is not installed.
plugin-disabled = Plugin { $plugin } is not enabled.
plugin-approval_required = Review the permissions of plugin { $plugin } before enabling it.
plugin-auth_type_missing = Plugin { $plugin } has no auth type { $auth_type }.
plugin-failed = Plugin { $plugin } failed: { $message }
plugin-abi = Plugin { $plugin } returned data Sendrook cannot read ({ $reason }).
plugin-timeout = Plugin { $plugin } did not finish within { $ms } ms.
plugin-memory = Plugin { $plugin } needed more than { $max } bytes of memory.
plugin-cancelled = Plugin { $plugin } was cancelled.
plugin-trap = Plugin { $plugin } stopped with an error ({ $reason }).
plugin-network_limit = Plugin { $plugin } sent more than { $max } requests in one call.
plugin-permission_denied = Plugin { $plugin } was not allowed to use { $permission } ({ $target }).
plugin-function_unknown = No enabled plugin provides the template function { $name }.
plugin-changed = Plugin { $plugin } changed on disk; review its permissions again.
plugin-missing = The files of plugin { $plugin } are missing or damaged.
ai-disabled = The assistant is off. Choose a provider in Settings.
ai-key_missing = No API key is saved for { $provider }.
ai-model_missing = Enter a model name for { $provider } in Settings.
ai-question_empty = Type a question first.
ai-endpoint_missing = Enter a base URL for { $provider } in Settings.
ai-header_invalid = The header { $name } cannot be a custom header; credentials go in the API key field.
ai-timeout_invalid = The idle timeout must be between 1 and 3600 seconds, not { $secs }.
ai-endpoint_invalid = The base URL { $url } is not valid.
ai-endpoint_insecure = An API key is only sent over HTTPS; { $url } uses plain HTTP.
ai-key_invalid = The provider rejected the API key.
ai-model_not_found = The provider has no model named { $model }.
ai-rate_limited = { $retry_after ->
        [0] The provider is rate limiting requests. Try again later.
       *[other] The provider is rate limiting requests. Try again in { $retry_after } s.
    }
ai-provider_error = The provider answered { $status }: { $message }
ai-unreachable = Could not reach { $endpoint } ({ $cause }).
ai-timeout = The provider did not answer in time ({ $phase }, { $secs } s).
ai-preview_expired = This preview is out of date. Review it again.
ai-busy = The assistant is already answering in this window.
ai-invalid_output = The suggested { $kind } could not be used ({ $reason }).
ai-reply_truncated = The reply was cut at the size limit.
ai-models_unavailable = Could not list models from { $provider } ({ $cause }). You can still type model names.
ai-tools_unavailable = Agent mode is not available here.
ai-tools_unsupported = The model { $model } does not accept tools. Turn Agent off or choose another model.
ai-agent_round_limit = The assistant stopped after { $max } steps. Ask again to continue.
ai-conversation_too_long = This conversation is too long to send (over { $limit } bytes). Start a new conversation.
ai-conversation_missing = This conversation has ended. Start a new conversation.
ai-tool_args_too_long = The model sent tool input over { $limit } bytes; nothing was run.
ai-tool_calls_limit = The model asked for more than { $max } tools at once; the rest were skipped.

# MCP server
mcp_server-port_in_use = Port { $port } is already in use. Pick another port for the MCP server.
mcp_server-bind_failed = The MCP server could not listen on port { $port }: { $reason }
mcp_server-port_invalid = Port { $port } can't be used. Pick a port from 1024 to 65535.
mcp_server-token_unavailable = No system keychain is available, so the MCP server can't keep its access token.
mcp_server-token_rejected = Sendrook rejected the access token. Copy the current token from Settings, Assistant.
mcp_server-app_unreachable = The Sendrook app isn't reachable on port { $port }.
mcp_server-permission_denied = You denied sending { $request }.
mcp_server-permission_timeout = Nobody answered the request to send { $request } within { $seconds } seconds.
mcp_server-permission_unavailable = Sending needs an open Sendrook window to ask you first.
mcp_server-busy = Too many sends are waiting for your answer. Try again later.
mcp_server-kind_unsupported = Requests of kind { $kind } can't be read or sent through the MCP server.
mcp_server-not_found = Nothing found for { $id }.
mcp_server-invalid_arguments = Invalid arguments: { $detail }
update-check_failed = Couldn't check for updates: { $reason }
update-not_pending = No update is ready to install. Check for updates first.
update-install_failed = Couldn't install the update: { $reason }
update-signature_invalid = The update's signature is not valid; it was not installed.
