# Sendrook

Local-first API client (Postman / Insomnia alternative) written in Rust. Collections are plain YAML files you can commit to git; the same engine powers the desktop app and the `sendrook` CLI.

Status: **distribution** — desktop app for macOS, Windows and Linux with in-app updates, and the `sendrook` CLI, both published on GitHub Releases (roadmap: `agents/planning/sendrook/ROADMAP.md`; maintainers: `RELEASING.md`).

## Install

**Desktop app**: download the newest build directly: macOS [Apple silicon](https://github.com/dante241/sendrook/releases/latest/download/Sendrook_aarch64.dmg) or [Intel](https://github.com/dante241/sendrook/releases/latest/download/Sendrook_x64.dmg) `.dmg`, Windows [`.msi`](https://github.com/dante241/sendrook/releases/latest/download/Sendrook_x64.msi), Linux [`.AppImage`](https://github.com/dante241/sendrook/releases/latest/download/Sendrook_amd64.AppImage) or [`.deb`](https://github.com/dante241/sendrook/releases/latest/download/Sendrook_amd64.deb); every file is on [GitHub Releases](https://github.com/dante241/sendrook/releases/latest). The app checks for a new version once a day (turn it off in Settings › Privacy; check now with Check for Updates… in the app menu) and installs it only when you ask.

**CLI** (`sendrook`), any of:

```sh
brew install dante241/tap/sendrook                                              # macOS, Linux x86_64
cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked  # from source, Rust 1.98+
```

or download `sendrook-<version>-<target>.tar.gz` (`.zip` on Windows) from the same release, check it against its `.sha256`, and put `sendrook` on your `PATH`.

## Build

Requires Rust 1.98 or newer.

```sh
cargo build --release
./target/release/sendrook --help
```

## CLI

```sh
sendrook init my-api --name "My API"          # create a workspace folder
sendrook send my-api/collections/x/ping.req.yaml   # print the response body
sendrook send ping.req.yaml -i --timing       # status line + headers, timing breakdown on stderr
sendrook send ping.req.yaml --format json     # one sendrook.send/1 JSON document on stdout
sendrook run my-api --env Staging             # run every collection of the workspace
sendrook run my-api/collections/shop --data customers.csv --reporter junit,json
sendrook run my-api/collections/shop --format json --trust
sendrook mcp my-api                           # MCP server over stdio for AI apps (Claude Desktop)
```

- `send` exit code: `0` when a response is received (any HTTP status, even with failed tests), `1` on error (`error[<code>]: <message>` on stderr), `130` when cancelled with Ctrl-C.
- `run <path>` takes a workspace folder, a collection or folder directory, or a `.req.yaml`; flags: `--env`, `--iterations N`, `--data FILE` (CSV or JSON, one iteration per row), `--delay-request MS`, `--bail`, `--folder NAME` (repeatable), `--trust`, `--reporter junit,json`, `--reporter-junit-export FILE`, `--reporter-json-export FILE`, `--format human|json`. It prints one line per request and its test lines, then a summary; reports without an export path go to `./sendrook-reports/<target>-<YYYYMMDD-HHMMSS>.{xml,json}`.
- `run` exit code: `0` all passed, `1` only test failures, `2` any error (request, setup, report file, bad flag), `130` cancelled with Ctrl-C.
- `--format json` prints exactly one JSON document (`sendrook.send/1` or `sendrook.run/1`) on stdout, secrets masked as `***`.
- Scripts of a workspace not trusted on this machine are skipped (with a `script.skipped_untrusted` warning); `--trust` runs them for that one call without saving the trust.
- A `.req.yaml` inside a workspace inherits settings from its folders, collection and workspace; a file outside any workspace uses defaults.
- `mcp [path]` speaks MCP (JSON-RPC) on stdin/stdout. When the app's MCP server is on (Settings › Assistant › MCP server, off by default), it bridges to it: the trusted workspaces of the app's recent list, and each send is asked in the app first. Otherwise it serves the trusted workspace at `path` (default: the one containing the current folder) read-only; sending is refused. Exit code `2` when that workspace is missing or not trusted.

Connecting an AI app (the token comes from Settings › Assistant › MCP server › Copy token):

```sh
# Claude Code, to the running app over HTTP (loopback only)
claude mcp add --transport http sendrook http://127.0.0.1:7731/mcp --header "Authorization: Bearer <token>"
```

```json
{ "mcpServers": { "sendrook": { "command": "sendrook", "args": ["mcp"] } } }
```

The JSON goes into Claude Desktop's `claude_desktop_config.json`; use the full path to `sendrook` if it is not on Claude Desktop's `PATH`.

## Workspace format

```
my-api/
  sendrook.yaml                  # workspace id, name, format_version, settings, collection order
  collections/<slug>/_collection.yaml
  collections/<slug>/<folder>/_folder.yaml
  collections/<slug>/.../<request>.req.yaml   # one file per request
  .sendrook/                     # local state, git-ignored
```

Example request:

```yaml
id: 01JC0000000000000000000002
name: Ping
method: POST
url: https://api.example.com/items
headers:
  - key: X-Trace
    value: "1"
body:
  type: raw
  lang: json
  text: |
    {"name": "demo"}
settings:
  timeout_ms: 5000
```

Settings (`timeout_ms`, `follow_redirects`, `max_redirects`, `verify_tls`, `proxy` as `http://…` or `socks5://…`, `client_cert`, `spill_bytes`) can be set on the workspace, collection, folder or request; the closest one wins. Full rules: `ARCHITECTURE.md`.

## Crates

| Crate | Role |
|---|---|
| `sendrook-model` | data types + deterministic YAML (pure) |
| `sendrook-workspace` | workspace files on disk |
| `sendrook-http` | transport: own HTTP/1.1 codec (exact header case/order), HTTP/2, TLS, proxies, redirects, timing |
| `sendrook-engine` | the single request pipeline used by GUI and CLI |
| `sendrook-cli` | `sendrook` binary |

## License

MIT OR Apache-2.0.
