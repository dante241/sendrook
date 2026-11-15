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
```

- Exit code `0` when a response is received (any HTTP status), `1` on error (`error[<code>]: <message>` on stderr), `130` when cancelled with Ctrl-C.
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
