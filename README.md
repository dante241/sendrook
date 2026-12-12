# Sendrook

Local-first API client (Postman / Insomnia alternative) written in Rust. Collections are plain YAML files you can commit to git; the same engine powers the desktop app (planned) and the `sendrook` CLI.

Status: **M0 foundation** — core crates and CLI. Desktop GUI, variables, auth, scripts and import come in later milestones (see `agents/planning/sendrook/ROADMAP.md`).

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
```

- `send` exit code: `0` when a response is received (any HTTP status, even with failed tests), `1` on error (`error[<code>]: <message>` on stderr), `130` when cancelled with Ctrl-C.
- `run <path>` takes a workspace folder, a collection or folder directory, or a `.req.yaml`; flags: `--env`, `--iterations N`, `--data FILE` (CSV or JSON, one iteration per row), `--delay-request MS`, `--bail`, `--folder NAME` (repeatable), `--trust`, `--reporter junit,json`, `--reporter-junit-export FILE`, `--reporter-json-export FILE`, `--format human|json`. It prints one line per request and its test lines, then a summary; reports without an export path go to `./sendrook-reports/<target>-<YYYYMMDD-HHMMSS>.{xml,json}`.
- `run` exit code: `0` all passed, `1` only test failures, `2` any error (request, setup, report file, bad flag), `130` cancelled with Ctrl-C.
- `--format json` prints exactly one JSON document (`sendrook.send/1` or `sendrook.run/1`) on stdout, secrets masked as `***`.
- Scripts of a workspace not trusted on this machine are skipped (with a `script.skipped_untrusted` warning); `--trust` runs them for that one call without saving the trust.
- A `.req.yaml` inside a workspace inherits settings from its folders, collection and workspace; a file outside any workspace uses defaults.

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

Settings (`timeout_ms`, `follow_redirects`, `max_redirects`, `verify_tls`, `proxy` as `http://…` or `socks5://…`, `client_cert`, `spill_bytes`) can be set on the workspace, collection, folder or request; the closest one wins. Full rules: `agents/planning/sendrook/ARCHITECTURE.md`.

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
