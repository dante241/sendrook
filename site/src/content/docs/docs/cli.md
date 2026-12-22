---
title: CLI
description: Every sendrook command with its main flags, exit codes and environment variables, for scripts and CI.
sidebar:
  order: 2
---

The `sendrook` command works on the same workspace files as the desktop app. It sends one request, runs a collection with tests and reports, load tests an endpoint, serves a mock server, and exposes a workspace to AI apps over MCP. Every command prints its own help with `--help`.

## Global flags

| Flag | What it does |
|---|---|
| `--help`, `-h` | Print help for `sendrook` or for one command. |
| `--version`, `-V` | Print the version. |
| `--lang <TAG>` | Language of messages, help and HTML reports, for example `en` or `vi`. |

Without `--lang`, the language comes from `LC_ALL`, then `LANG`, then English.

```sh
sendrook run ./api --lang vi
```

## sendrook init

Create a new workspace in a directory. The workspace you create this way is trusted, so its scripts run.

```sh
sendrook init <DIR> [--name <NAME>]
```

| Argument or flag | Meaning |
|---|---|
| `<DIR>` | Directory of the new workspace. |
| `--name <NAME>` | Workspace name. Default: the directory name. |

## sendrook send

Send one `.req.yaml` request and print the response body.

```sh
sendrook send <FILE> [--env <NAME_OR_ID>] [--var KEY=VALUE] [-i] [--timing]
```

| Flag | Meaning |
|---|---|
| `-i`, `--include` | Print the status line and headers before the body. |
| `--timing` | Print a timing breakdown (DNS, connect, TLS, first byte, download, total) to stderr. |
| `--env <NAME_OR_ID>` | Environment to use. Default: the active environment. |
| `--var KEY=VALUE` | Set a variable for this send. Repeatable; the last one wins. |
| `--env-file <PATH>` | Read variables from a dotenv file. They override the environment. |
| `--strict` | Fail without sending when a template has a warning. |
| `--cookie-jar <FILE>` | Load cookies from this JSON file before the send and save them back after it. A missing file is an empty jar. |
| `--cacert <PATH>` | Also trust the CA certificates in this PEM file. Repeatable. |
| `--trust` | Run the scripts and local MCP server commands of this workspace for this send, even if it is not trusted. The trust is not saved. |
| `--format human\|json` | `json` prints one machine-readable document on stdout. |

`send` handles HTTP, GraphQL queries and mutations, SOAP, and one gRPC or MCP call. WebSocket, SSE, Socket.IO and MQTT requests and GraphQL subscriptions are refused before any connection.

```sh
sendrook send users/list.req.yaml --env staging -i
```

## sendrook run

Run a workspace, collection, folder or request and report the results.

```sh
sendrook run <PATH> [--env <NAME_OR_ID>] [--data <FILE>] [--reporter junit,json,html]
```

| Flag | Meaning |
|---|---|
| `--env <NAME_OR_ID>` | Environment to use. Default: the active environment. |
| `--iterations <N>` | Number of iterations, at least 1. Default: one per data row, else 1. |
| `--data <FILE>` | CSV or JSON data file. Each row is the data of one iteration. |
| `--delay-request <MS>` | Wait this many milliseconds between requests. |
| `--bail` | Stop at the first failed test or error. |
| `--folder <NAME>` | Run only this folder, by name. Repeatable. |
| `--trust` | Run the scripts of this workspace for this run, even if it is not trusted. The trust is not saved. |
| `--reporter <LIST>` | Report files to write, comma separated: `junit`, `json`, `html`. |
| `--reporter-junit-export <FILE>` | Path of the JUnit XML report. |
| `--reporter-json-export <FILE>` | Path of the JSON report. |
| `--reporter-html-export <FILE>` | Path of the HTML report. |
| `--format human\|json` | `json` prints one machine-readable document on stdout. |

Reports go to `sendrook-reports/<target>-<time>.xml`, `.json` or `.html` unless you give a path. `run` sends HTTP, SOAP and GraphQL queries and mutations; other request kinds are skipped with a warning.

```sh
sendrook run ./api --env ci --reporter junit,html --bail
```

## sendrook load

Load test a collection, folder or request: virtual users send it for a while. It prints one line per second and a summary.

```sh
sendrook load <PATH> [--vus <N>] [--rps <N>] [--duration <D>] [--max-p95 <D>]
```

| Flag | Meaning |
|---|---|
| `--folder <NAME>` | Load only this folder, by name. Repeatable. |
| `--env <NAME_OR_ID>` | Environment to use. Default: the active environment. |
| `--var KEY=VALUE` | Set a variable for this load test. Repeatable; the last one wins. |
| `--env-file <PATH>` | Read variables from a dotenv file. They override the environment. |
| `--vus <N>` | Number of virtual users. Default 10, at most 100. |
| `--rps <N>` | Target requests per second over all users, at most 500. Default: as fast as the users go. |
| `--duration <D>` | How long to send, for example `30s`, `2m` or `1m30s`. Default `30s`, at most `10m`. |
| `--ramp-up <D>` | Time over which the users start, at most the duration. Default `0s`. |
| `--no-limits` | Lift the caps on users, requests per second and duration. |
| `--max-error-rate <P>` | Fail with exit code 1 when the error rate is above this percentage, for example `1` or `1%`. |
| `--max-p95 <D>` | Fail with exit code 1 when the 95th percentile latency is above this duration, for example `500ms`. |
| `--reporter <LIST>` | Report files to write, comma separated: `json`, `html`. |
| `--reporter-json-export <FILE>` | Path of the JSON report. |
| `--reporter-html-export <FILE>` | Path of the HTML report. |
| `--format human\|json` | `json` prints one machine-readable document on stdout. |

Scripts never run during a load test, and there is no `--trust` flag. Request errors alone do not fail the command; only a threshold does.

```sh
sendrook load ./api/checkout --vus 50 --duration 2m --max-error-rate 1%
```

## sendrook import

Import Postman, Insomnia, OpenAPI 3, Swagger 2.0, Bruno, HAR or curl files and folders into a workspace.

```sh
sendrook import <PATH>... --workspace <DIR> [--dry-run]
```

| Argument or flag | Meaning |
|---|---|
| `<PATH>...` | Files or folders to import. |
| `--workspace <DIR>` | Workspace directory to import into. |
| `--dry-run` | Only print what would be imported; change nothing. |

## sendrook export

Export a request as code, or a collection or folder as a Postman collection, HAR or OpenAPI 3 document. Bruno and Swagger 2.0 are import only.

```sh
sendrook export <PATH> --as <ID> [--env <NAME_OR_ID>] [-o <FILE>]
```

| Argument or flag | Meaning |
|---|---|
| `<PATH>` | Request file (`.req.yaml`), or collection or folder directory. |
| `--as <ID>` | Output format. For a request: `curl`, `httpie`, `wget`, `rust-reqwest`, `js-fetch`, `python-requests`, `go-nethttp`, `php`, `java`, `csharp`, `swift`, `kotlin`. For a collection or folder: `postman`, `har`, `openapi3`. |
| `--env <NAME_OR_ID>` | Environment for the snippet. Default: the active environment. |
| `-o <FILE>` | Write to this file instead of stdout. |

```sh
sendrook export users/list.req.yaml --as curl
```

## sendrook mock

Serve a mock server of an OpenAPI spec or of a collection's saved examples on `127.0.0.1` until Ctrl-C. It reloads when you edit the spec or an example.

```sh
sendrook mock [SPEC_PATH] [--collection <NAME_OR_ID>] [--port <PORT>]
```

| Argument or flag | Meaning |
|---|---|
| `[SPEC_PATH]` | OpenAPI spec file in the workspace's `specs/` folder. |
| `--collection <NAME_OR_ID>` | Serve the saved examples of this collection. With a spec, it replaces the collections linked to the spec. A spec, this flag or both is required. |
| `--port <PORT>` | Port on `127.0.0.1`. Default 4010; `0` picks a free port. |
| `--latency <MS>` | Delay before every response, in milliseconds (0 to 60000). |
| `--error-rate <PCT>` | Percentage of requests answered with an injected 500 error (0 to 100, for example `5` or `5%`). |
| `--seed <N>` | Seed of the error draws, for a repeatable sequence. |
| `--format human\|json` | `json` prints machine-readable lines on stdout. |

```sh
sendrook mock specs/petstore.yaml --port 4010
```

## sendrook mcp

Serve Sendrook to AI apps over stdio with the Model Context Protocol. Stdout carries JSON-RPC only; every human message goes to stderr.

```sh
sendrook mcp [PATH]
```

When the desktop app has its MCP server turned on and is running, `sendrook mcp` bridges to it: the AI app gets every tool of the app, and sends are confirmed in the app. Otherwise it serves read-only tools for `PATH` (default: the nearest folder above the current one that holds `sendrook.yaml`), which must be a trusted workspace.

In Claude Desktop, add a server whose command is `sendrook` with the argument `mcp`:

```json
{ "mcpServers": { "sendrook": { "command": "sendrook", "args": ["mcp"] } } }
```

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Done. For `run`, every test passed. For `mock`, stopped with Ctrl-C. |
| `1` | The command failed: an error in `send`, `init`, `import` or `export`, a failed test in `run`, a failed threshold in `load`. |
| `2` | Wrong usage (unknown flag, missing argument); `run`, `load`, `mock` or `mcp` could not start (no workspace, unknown environment, port in use); a report was not written; or a request in `run` ended with an error instead of a response, such as a connection error or a timeout. |
| `130` | Cancelled with Ctrl-C during `send`, `run` or `load`. A cancel wins over failed tests or thresholds. |

## Environment variables

| Variable | Meaning |
|---|---|
| `SENDROOK_DATA_DIR` | Folder of `settings.json`, which holds the list of trusted workspaces. The app uses the same file. Default: the app's data folder. |
| `SENDROOK_SECRET_STORE` | Where secrets come from: `os` (the system keychain, the default), `file` (the encrypted `.sendrook/secrets.age` file) or `none`. |
| `SENDROOK_SECRETS_PASSPHRASE` | Passphrase that unlocks the encrypted secrets file. The CLI never prompts for it. |
| `LC_ALL`, `LANG` | Language of messages when `--lang` is not given. |

A secret the CLI cannot read stays as `{{name}}` with a warning; with `--strict`, `send` fails instead.
