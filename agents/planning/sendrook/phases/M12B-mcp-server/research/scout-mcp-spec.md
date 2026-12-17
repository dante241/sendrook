# M12B — MCP server: spec research (server side)

Sources (primary): MCP spec [2025-11-25 transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports), [2025-11-25 lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle), [2025-11-25 tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools), [pagination](https://modelcontextprotocol.io/specification/2025-11-25/server/utilities/pagination), [cancellation](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/cancellation), [elicitation](https://modelcontextprotocol.io/specification/2025-11-25/client/elicitation), [authorization](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization), [security best practices](https://modelcontextprotocol.io/specification/2025-11-25/basic/security_best_practices), [2026-07-28 changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog), [2026-07-28 versioning](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning), [2026-07-28 Streamable HTTP](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http), [2026-07-28 stdio](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio), [local server security](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/local-server-security), [connect local servers (Claude Desktop)](https://modelcontextprotocol.io/docs/develop/connect-local-servers), [Claude connectors](https://claude.com/docs/connectors/custom/add-unlisted), [Claude Code MCP](https://code.claude.com/docs/en/mcp), [client support table (secondary, 2026-10-08)](https://mcpstepbystep.com/learn/mcp-client-support).

## 1. Findings

### 1.1 Versions and eras
- **The repo client already lines up.** `crates/mcp/src/client.rs`: `MODERN_VERSION = "2026-07-28"`, `LEGACY_VERSION = "2025-11-25"`, `LEGACY_ACCEPTED = ["2025-11-25","2025-06-18","2025-03-26","2024-11-05"]`. `http.rs` sends `Accept: application/json, text/event-stream`, `Mcp-Method`, `Mcp-Name`, `MCP-Protocol-Version` and `Mcp-Session-Id`, and **no `Origin`**. That makes our own `Client` a ready harness for server tests.
- **`2026-07-28` ("modern") changed a lot** ([changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog)):
  - No `initialize`/`initialized` and no `Mcp-Session-Id`.
  - Every request carries `_meta.io.modelcontextprotocol/{protocolVersion,clientCapabilities,clientInfo}`.
  - `server/discover` is **MUST**.
  - The GET stream is replaced by `subscriptions/listen`.
  - `ping` and `logging/setLevel` are removed.
  - Server→client requests are replaced by MRTR (`resultType:"input_required"`).
  - Every result has `resultType` (`"complete"`).
  - List results need `ttlMs` and `cacheScope`.
  - SSE resumability is removed.
  - Error codes: `-32020` HeaderMismatch, `-32021` MissingRequiredClientCapability, `-32022` UnsupportedProtocolVersion. Resource-not-found changes from `-32002` to `-32602`.
- **Who speaks what:** Claude Code negotiates `2026-07-28` by default over HTTP and stdio. Claude Desktop local servers, Cursor and VS Code are **unconfirmed** ([table](https://mcpstepbystep.com/learn/mcp-client-support), dated 2026-10-08) → the server **must be dual-era** ([versioning § compat matrix](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning): "Legacy client | Dual-era server → Works").
- **How a dual-era server picks the era:** a request carrying the modern `_meta` is served statelessly. An `initialize` selects legacy semantics for that stdio process or HTTP session. Both may share one endpoint.

### 1.2 Streamable HTTP, legacy (`2025-03-26` → `2025-11-25`) ([transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports))
- **One endpoint path** that supports POST and GET. A POST body is one JSON-RPC message. (`2025-03-26` also allowed batches; receivers **MUST** accept them. Removed in `2025-06-18`.)
- **Notification or response POST** → **202, no body**. A request → `application/json` **or** `text/event-stream`, and the client must support both.
- **GET** → an SSE stream, or **405** if the server offers none.
- **Sessions:** the session id is optional, minted in the `InitializeResult` response header `MCP-Session-Id`. It must be visible ASCII and cryptographically secure. A request without it (other than `initialize`) → **400**. An unknown or expired id → **404** (the client re-initializes). **DELETE** with the id ends the session (or 405).
- **`MCP-Protocol-Version` header** is required from `2025-06-18`. If it is missing → assume `2025-03-26`. An invalid or unsupported value → **400**.
- **Old HTTP+SSE (`2024-11-05`):** separate `GET /sse` + `endpoint` event. Deprecated; servers only "should continue to host" it if they want old clients. **Not needed:** the stdio bridge covers those clients.

### 1.3 Streamable HTTP, modern (`2026-07-28`) ([streamable-http](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http))
- **POST only**; GET/DELETE → **405**. Ignore `Mcp-Session-Id` and `Last-Event-ID`.
- **Required headers:** `MCP-Protocol-Version`, `Mcp-Method`, and `Mcp-Name` for `tools/call`. They must equal the body; otherwise → **400 + `-32020`**. `Mcp-Name` may be `=?base64?…?=`.
- **Errors:** unsupported version → **400 + `-32022`** with `data.supported`. Unknown method → **404 + `-32601`**.
- **Cancellation:** on HTTP, closing the response stream is the cancellation. Over stdio, `notifications/cancelled` is used.
- **SSE:** use `X-Accel-Buffering: no` if SSE is used.

### 1.4 Security for local servers
- **Origin** ([transports §Security](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)): servers MUST validate it on every connection. Present and invalid → **403**. Servers SHOULD bind 127.0.0.1 and SHOULD authenticate.
- **Binding is not authentication:** "Binding to 127.0.0.1 is not an authentication boundary: such components need real authentication and origin validation" ([local server security](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/local-server-security)).
- **Best-practice options** ([best practices §Local MCP Server Compromise](https://modelcontextprotocol.io/specification/2025-11-25/basic/security_best_practices)): use stdio, or for HTTP "require an authorization token" or a Unix socket. Session ids MUST be secure and random, and MUST NOT be used as authentication.
- **OAuth is optional** ([authorization](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization): "Authorization is OPTIONAL"). stdio "SHOULD NOT" use it and takes credentials from the environment. A static bearer token is fine.
  - **Trap:** a `401` makes some clients start OAuth discovery (`/.well-known/oauth-protected-resource`). Claude Code does not flag OAuth when the user configured an `Authorization` header ([Claude Code docs](https://code.claude.com/docs/en/mcp), "a 401 or 403 while connecting doesn't flag the server").
- **What clients send:** desktop clients are non-browser Node or Electron main-process code and send **no `Origin`**. [INFERENCE: not observed on the wire; our own client sends none either.] A DNS-rebinding attack comes from a browser page, which *does* send `Origin` and a foreign `Host`. So: absent `Origin` → allowed (token still required). Present `Origin` → must be on the allowlist. **Also check `Host`** against `127.0.0.1:<port>`, `localhost:<port>` and `[::1]:<port>`; this is the TS SDK's `hostHeaderValidation`/`localhostHostValidation` default ([SDK](https://ts.sdk.modelcontextprotocol.io/v2/api/@modelcontextprotocol/express/middleware/hostHeaderValidation.html)).
- **Tool security** ([tools §Security](https://modelcontextprotocol.io/specification/2025-11-25/server/tools)):
  - Servers MUST validate inputs, enforce access control, rate-limit and sanitize outputs.
  - A human SHOULD be able to deny invocations. Clients MUST treat annotations from untrusted servers as untrusted, so **our own Alert is the gate, not the host's prompt**.

### 1.5 Lifecycle and messages (legacy) ([lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle))
- **`initialize`:** the server answers with the same version if it supports it, else its latest. Answer `{protocolVersion, capabilities:{tools:{listChanged:false}}, serverInfo{name,title?,version}, instructions?}`. Then the client sends `notifications/initialized`.
- **Before `initialized`:** the server SHOULD NOT send requests other than ping or logging. Shutdown = stdin EOF (stdio) or connection close / DELETE (HTTP).
- **`ping`:** answer `{}` (legacy only; removed in modern).
- **`notifications/cancelled {requestId, reason?}`** ([cancellation](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/cancellation)): the receiver SHOULD stop and SHOULD NOT respond. Unknown ids are ignored. `initialize` must not be cancelled.
- **`notifications/progress`:** only when the request carried `_meta.progressToken`. Shape `{progressToken, progress, total?, message?}`. Optional.
- **Errors:** JSON-RPC `-32700` parse, `-32600` invalid request, `-32601` method not found, `-32602` invalid params (also unknown tool and bad cursor), `-32603` internal. Legacy resource-not-found is `-32002`, which we don't need (no resources). `2025-11-25` adds `URLElicitationRequiredError`, which we don't use.
- **Tool definition:** `name` (1–128 chars of `[A-Za-z0-9_.-]`), `title?`, `description`, `inputSchema` (JSON Schema 2020-12, must not be null; for no arguments use `{type:object, additionalProperties:false}`), `outputSchema?`, `annotations?`, `execution.taskSupport` (default `forbidden`).
- **Tool result:**
  - `content[]` (`text` | `image` | `resource_link` | …), `structuredContent?`, `isError?`.
  - If `outputSchema` is set, the server **MUST** return conforming `structuredContent`, and SHOULD also include the same JSON as a text block.
  - Protocol errors (unknown tool, malformed call) are JSON-RPC errors. Execution and validation errors are `isError:true` with text the model can act on.
- **Annotations** (hints; [schema](https://modelcontextprotocol.io/specification/2026-07-28/schema)): `readOnlyHint` (default false), `destructiveHint` (default true), `idempotentHint` (default false), `openWorldHint` (default true).
- **Pagination** ([pagination](https://modelcontextprotocol.io/specification/2025-11-25/server/utilities/pagination)): only for `*/list`. `nextCursor` is opaque and the server picks the page size. Invalid cursor → `-32602`.
- **What appeared when:** `annotations` in 2025-03-26; `structuredContent`, `outputSchema`, `title`, elicitation and the `MCP-Protocol-Version` header in 2025-06-18.

### 1.6 Elicitation (server asks the user through the client)
- **Form mode** (`elicitation/create {mode:"form", message, requestedSchema}`; flat primitives only) and **URL mode** (2025-11-25). The answer is `{action: accept|decline|cancel, content}`. Only allowed if the client declared `capabilities.elicitation` ([elicitation](https://modelcontextprotocol.io/specification/2025-11-25/client/elicitation)). In `2026-07-28` it is an MRTR `inputRequests` entry, not a server request.
- **Why not rely on it for Allow/Deny:**
  - The server cannot prove a human answered: the host may auto-accept or render it poorly.
  - Support among target clients is unconfirmed, and the legacy and modern mechanics differ.
  - The request preview would be shown in the host's UI, not ours.
  - The spec forbids asking for secrets through forms.
- **Sampling is not needed** (and is Deprecated in 2026-07-28).

### 1.7 stdio and client configuration
- **stdio rules** ([stdio](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio)):
  - One JSON-RPC message per line with no embedded newlines; stdout carries **only** MCP messages, logs go to stderr.
  - The server exits on stdin EOF.
  - Modern era: the server MUST NOT write requests to stdout, and `notifications/cancelled` is the cancel signal.
  - Dual-era clients probe with `server/discover` first. A dual-era server answers it, and also answers `initialize`.
- **Claude Desktop** ([connect local servers](https://modelcontextprotocol.io/docs/develop/connect-local-servers)): the config file is `~/Library/Application Support/Claude/claude_desktop_config.json` →
  `{"mcpServers":{"sendrook":{"command":"/Applications/Sendrook.app/Contents/MacOS/sendrook","args":["mcp"]}}}`
  - stdio only.
  - Logs go to `~/Library/Logs/Claude/mcp-server-sendrook.log` (that file is our stderr).
  - It needs an absolute path because a GUI launch has a minimal `PATH`. [INFERENCE]
  - Claude Desktop **custom connectors (URL) connect from Anthropic's infrastructure and must be publicly reachable on 443** ([connectors](https://claude.com/docs/connectors/custom/add-unlisted)), so **`127.0.0.1:7731` cannot be used directly by Claude Desktop**. The ways in are the `sendrook mcp` stdio bridge, `npx mcp-remote http://127.0.0.1:7731/mcp --header …` (a third-party Node bridge; the local-security page warns that such bridges "have had critical flaws"), or an `.mcpb` desktop extension.
- **Claude Code:** `claude mcp add --transport http sendrook http://127.0.0.1:7731/mcp --header "Authorization: Bearer <token>"`, or for stdio `claude mcp add sendrook -- sendrook mcp`. Output limits: warning at 10k tokens, default maximum 25k (`MAX_MCP_OUTPUT_TOKENS`), and text results over 50,000 characters are saved to a file ([docs](https://code.claude.com/docs/en/mcp)).
- **Cursor:** `~/.cursor/mcp.json` with `url` + `headers`, or `command`. [Not re-read here; [cursor docs](https://cursor.com/docs/context/mcp)]

### 1.8 Tools exposed by other API clients
| Product | Transport | Tools (relevant) | Notes |
|---|---|---|---|
| **Bruno** ([docs](https://docs.usebruno.com/ai/mcp/tools)) | local stdio | read: `list_collections`, `list_requests`, `get_request`, `list_folders`, `list_environments`, `get_environment`; run: `execute_request` (120 s), `run_collection`; write: 8 tools | Every tool is marked readOnly or destructive. Credential headers are masked; secret values are removed; **response bodies are returned in full, not truncated**. |
| **Hoppscotch** ([docs](https://docs.hoppscotch.io/documentation/clients/mcp-server/tools)) | stdio → cloud API | 53 tools in profiles (`minimal` 22 / `core` 39); `execute_request` takes a raw method+URL; `generate_code` | `execute_request` is marked destructive + openWorld; it refuses private and loopback targets and caps the body; secret scrubbing is "best-effort"; there is **no server-side confirmation**. |
| **Postman** ([docs](https://learning.postman.com/docs/developer/postman-api/postman-mcp-server/overview)) | remote HTTP + local stdio | camelCase wrappers of the cloud API (`getCollection`, `runCollection`, `createCollectionRequest`, …); Minimal 42 / Full 234 tools | API-key auth; a large catalog. |
| **Insomnia** | — | Insomnia is an MCP *client* ([Kong](https://developer.konghq.com/insomnia/mcp-clients-in-insomnia)); only a third-party `mcp-insomnia` exists | — |

**Lesson:** Bruno is the closest analogue (local, file-based). Our differences: a server-side Allow/Deny before each send, the trust gate, and a body cap.

## 2. Proposed shape and options

**Versions:** modern `2026-07-28` + legacy `2025-11-25`, `2025-06-18` and `2025-03-26`. Reuse `MODERN_VERSION`/`LEGACY_ACCEPTED` (`2024-11-05` only over stdio, since its HTTP transport is the old one). `initialize` echoes a supported version, else answers `LEGACY_VERSION`.
- **Option A (recommended):** support batch arrays only when the negotiated version is `2025-03-26`.
- **Option B:** don't offer `2025-03-26` (simpler). No known target client is limited to 2025-03-26. [INFERENCE]

**HTTP serving (simplest compliant):**
- `POST /mcp` only, always answering `application/json`. GET → 405. DELETE → 204 to end a legacy session (405 is also allowed). Modern era: ignore `Mcp-Session-Id`.
- Legacy sessions: a random 128-bit id held in a map on the server *instance* (no `static`).
- Never send server→client requests. Then the stdio bridge only maps line ⇄ POST.
- Option: SSE only to carry `notifications/progress` while the permission Alert waits; YAGNI.

**Request checks, in order:**
1. Bind 127.0.0.1.
2. `Host` on the localhost allowlist, else 403.
3. `Origin` absent or on the allowlist, else 403 (no CORS headers; OPTIONS → 405).
4. `Authorization: Bearer <token>`, compared in constant time, else 401 + `WWW-Authenticate: Bearer`.
5. Body ≤ cap.
6. Version and header checks (modern: `-32020`/`-32022`).
7. Dispatch.

**Bridge (`sendrook mcp`):** a byte bridge. It reads stdin lines and POSTs them with the token. For the modern era it copies the `MCP-Protocol-Version`/`Mcp-Method`/`Mcp-Name` headers from the body; for the legacy era it keeps `Mcp-Session-Id`. It writes the JSON answer (or each SSE `data:` line) to stdout, writes nothing for 202, and logs only to stderr. Turning cancellation into closing the HTTP stream is optional.

**Tools (v1):**
| Tool | Input schema (`additionalProperties:false`) | Annotations | Output |
|---|---|---|---|
| `list_collections` | `{workspace?: string, cursor?: string, query?: string}` | readOnly ✓, openWorld ✗ | Trusted workspaces → collections → request summaries `{id, name, method, url (template, masked)}`; `nextCursor` in `structuredContent` (tool-level paging, about 200 items per page) |
| `read_request` | `{request_id: string, environment?: string}` | readOnly ✓, openWorld ✗ | Masked definition (method, URL, headers, query and body with secrets as `{{var}}` or `***`) |
| `send_request` | `{request_id: string, environment?: string}` (no ad-hoc URL in v1) | readOnly ✗, destructive ✓, idempotent ✗, openWorld ✓ | `{status, elapsed_ms, headers (masked), body (≤ ~32 KiB text, `truncated`, `size`)}` or `isError` |

- Give every tool an `outputSchema` + `structuredContent` (≥ 2025-06-18) and repeat the JSON as a text block.
- Unknown tool → `-32602`. Bad arguments, untrusted workspace, Deny or timeout → `isError:true` with the `mcp_server.*` code in the text.
- Modern results add `resultType:"complete"`; `tools/list` adds `ttlMs` and `cacheScope:"private"`.

## 3. Risks
- **Claude Desktop cannot use HTTP to localhost:** the ROADMAP demo depends on the stdio bridge and on the app running.
- **Client timeouts:** the TS SDK default request timeout is 60 s. [INFERENCE; `DEFAULT_REQUEST_TIMEOUT_MSEC`] A 60 s permission timeout races it, so make it shorter (about 45 s). Progress only resets the timer when the client opts in.
- **`localhost` may resolve to `::1`** while we bind 127.0.0.1. Documented configs should say `127.0.0.1`.
- **Masking is best-effort** (Hoppscotch's warning). Mask the response with the send's secrets *and* cap the body; prompt injection can come back in response bodies.
- **Tool descriptions are read by the model as instructions:** keep them static and plain.
- **A 401 can trigger OAuth discovery** in some clients: answer 404 on `/.well-known/*`.
- **The spec moves quickly:** `2026-07-28` drafts renumbered error codes, so pin codes to the spec, not to SDK constants.

## 4. Rough AC list (testable)
1. The listener binds only 127.0.0.1:<port>. If the port is taken → `mcp_server.port_in_use`. Off by default.
2. Missing or wrong bearer token → 401 and no dispatch. Correct token → 200.
3. Foreign `Origin` → 403. Absent `Origin` + valid token → OK. `Host: evil.example:7731` → 403. No `Access-Control-Allow-*` header on any response.
4. Legacy `initialize` with each of 2025-11-25/06-18/03-26 echoes the version. An unknown version → `2025-11-25`. The response carries a random `MCP-Session-Id`. A request without the session → 400; an expired session → 404; DELETE ends it.
5. Legacy notification or response POST → 202 with an empty body. GET → 405. `ping` → `{}`.
6. Modern: `server/discover` → `supportedVersions` includes 2026-07-28. `tools/call` with a mismatched `Mcp-Name` → 400 + `-32020`. Unknown version → 400 + `-32022` with `supported`. Unknown method → 404 + `-32601`.
7. `tools/list` returns 3 tools with valid `inputSchema`/`outputSchema` and the annotations above. Modern results carry `resultType`, `ttlMs` and `cacheScope`.
8. Unknown tool → JSON-RPC `-32602`. Bad arguments → `isError:true`.
9. A tool on an untrusted workspace → `isError` with `workspace.trust_required`; `--trust` does not bypass it.
10. `send_request` makes no network request until the user clicks Allow. Deny or timeout (< 60 s) → `isError`, and the server under test receives 0 requests.
11. `notifications/cancelled` (stdio) or a closed HTTP stream while the Alert is open → Alert dismissed, no send, no response.
12. Send output: secret values are absent from the result (checked by searching the output for them); the body is capped and has `truncated:true`.
13. stdio: stdout carries only valid JSON-RPC lines while logs appear on stderr; the process exits on stdin EOF.
14. The bridge round-trips our own `sendrook_mcp::client::Client` in both eras against the app server. Without the app, `send_request` → `mcp_server.permission_unavailable`.
15. [manual] Claude Desktop (config above) lists collections, reads a request, and sends after Allow.

## 5. MUST/SHOULD checklist (AC sources)
| # | Level | Item | Ref |
|---|---|---|---|
| 1 | MUST | Validate `Origin`; present and invalid → 403 | transports §Security |
| 2 | SHOULD | Bind 127.0.0.1; authenticate every connection | same |
| 3 | SHOULD | Local HTTP servers: require an auth token | best practices §Local |
| 4 | MUST | One endpoint; notification/response POST → 202 no body; request → JSON or SSE | transports §Sending |
| 5 | MUST | GET → SSE or 405 | §Listening |
| 6 | MUST | Session id: visible ASCII, secure random; 404 after termination | §Session; best practices |
| 7 | MUST | Unsupported `MCP-Protocol-Version` → 400; missing → assume 2025-03-26 | §Protocol Version Header |
| 8 | MUST | Answer `initialize` with the same or another supported version, plus capabilities and serverInfo | lifecycle |
| 9 | MUST | Declare the `tools` capability | tools §Capabilities |
| 10 | MUST | `outputSchema` ⇒ conforming `structuredContent`; SHOULD repeat it as text | tools §Output Schema |
| 11 | MUST | Validate inputs, access control, rate limit, sanitize outputs | tools §Security |
| 12 | SHOULD | Human in the loop able to deny invocations | tools §User Interaction |
| 13 | SHOULD | Invalid cursor → -32602; stable cursors | pagination |
| 14 | SHOULD | On cancel: stop and don't respond; ignore unknown ids | cancellation |
| 15 | MUST | stdio: stdout only MCP messages, newline-delimited; logs on stderr | stdio |
| 16 | MUST | (modern) implement `server/discover`; headers match body, else 400/-32020; unsupported version → 400/-32022; unknown method → 404/-32601; GET/DELETE → 405 | 2026-07-28 versioning, streamable-http |
| 17 | MUST | (modern) `resultType` on results; `ttlMs` + `cacheScope` on list results | 2026-07-28 changelog 8, minor 5 |
| 18 | MUST NOT | Ask for secrets via form elicitation | elicitation |

## Bổ sung bản đồ
- **Entry points (repo):**
  - `sendrook_mcp::client::{MODERN_VERSION, LEGACY_VERSION, LEGACY_ACCEPTED}`; the `_meta` key consts (`VERSION_KEY`, `CLIENT_INFO_KEY`, `CAPABILITIES_KEY`) are private → make them `pub` to share.
  - `transport::MAX_MESSAGE_BYTES` (16 MiB) is the body/line cap.
  - `stdio::read_line` (private) is the capped line reader.
  - `fixture::answer(era, id, method, params)` is a working server-side reference for both handshakes, including `server/discover` and `input_required`.
  - `http.rs` lines ~134-146 hold the header names the bridge must copy.
- **To add a protocol revision:** `MODERN_VERSION`/`LEGACY_ACCEPTED` → the server's supported-version list → the version-dependent fields (`structuredContent`, `title`, `resultType`, `ttlMs`) → the fixture's eras.
- **To add a tool:** its schema + annotations in the server's tool list → its `Tools::call` arm → masking of its output → `isError` codes `mcp_server.*` → `errors.ftl` en + vi.
- **To make Claude Desktop work:** the CLI `sendrook mcp` bridge (stdio ⇄ `POST 127.0.0.1:<port>/mcp` with the keychain token) → document the absolute path to the binary in the config.
- **Traps:**
  - Copying the mock server's `Access-Control-Allow-Origin: *` re-opens DNS rebinding.
  - Writing to stdout in the bridge breaks the client.
  - A 60 s permission timeout equals the SDK client timeout.
  - `localhost` → `::1`.
  - Treating "Origin absent" as invalid locks out every desktop client.
  - Relying on client `destructiveHint` prompts instead of our own Alert.
  - Returning a raw `RequestDraft` from `read_request` leaks secrets; use the masked export path.
