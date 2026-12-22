---
title: Quick start
description: Install Sendrook, create a workspace, send a first request and run a collection from the command line.
sidebar:
  order: 1
---

A Sendrook workspace is a folder of YAML files. The desktop app and the `sendrook` command read and write the same files, so everything below works the same way in a terminal, in CI and in the app.

## 1. Install

Get the desktop app, the CLI or both from the [Download](/download/) page. On macOS and Linux x86_64 the CLI also comes from Homebrew:

```sh
brew install dante241/tap/sendrook
```

Check that it is on your `PATH`:

```sh
sendrook --version
```

## 2. Create a workspace

```sh
sendrook init my-api --name "My API"
```

This creates the folder `my-api` with a `sendrook.yaml` manifest and a `.gitignore` that keeps local state and `.env` secrets out of Git. You can also open the folder in the desktop app: requests you create there are saved as files in the same layout.

## 3. Add and send a request

A collection is a folder under `collections/` with a `_collection.yaml`; each request is one `.req.yaml` file. Create `my-api/collections/demo/_collection.yaml`:

```yaml
id: 01JC0000000000000000000001
name: Demo
```

and `my-api/collections/demo/ping.req.yaml`:

```yaml
id: 01JC0000000000000000000002
name: Ping
method: GET
url: https://example.com/
assertions:
- target:
    kind: status
  op: eq
  expected: '200'
```

Every item needs its own `id` (a ULID). The app generates one for you; when you write files by hand, any unique ULID works.

Send it and print the status line and headers before the body:

```sh
sendrook send my-api/collections/demo/ping.req.yaml -i
```

`send` exits with `0` when a response arrives, whatever its HTTP status, and `1` on an error such as a DNS failure or a timeout.

## 4. Run the collection

```sh
sendrook run my-api
```

`run` sends every request of the workspace in order, prints one line per request with its test results, then a summary:

```text
Ping  GET 200 OK  147 ms
[test] pass Status == 200
1 request: 1 passed, 0 failed, 0 errors, 0 skipped; 1 test, 0 failed; 149 ms
```

It exits with `0` when everything passed, `1` when only tests failed and `2` on any other error, so a CI job fails on its own. Add `--reporter junit` to write a JUnit report your CI can show.

## Next

- [CLI](/docs/cli/): every command and flag.
- [Collection format](/docs/collection-format/): the files of a workspace, so you can review changes in Git or write requests by hand.
