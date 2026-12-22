---
title: Collection format
description: How a Sendrook workspace is stored on disk, file by file, so you can review it in Git or write it by hand.
sidebar:
  order: 3
---

A workspace is a plain folder of YAML files: one file per request, one folder per collection or folder. There is no database and no export step. Commit the folder to Git and a change to one request is a change to one file.

## Layout

```text
my-api/
  sendrook.yaml                 # workspace id, name, format_version, settings, collection order
  collections/
    users-service/
      _collection.yaml          # collection auth, scripts, variables, order of its children
      auth/
        _folder.yaml            # folder auth, scripts, order of its children
        login.req.yaml
      list-users.req.yaml
  environments/
    dev.env.yaml
    prod.env.yaml
  .sendrook/                    # local to this machine, git-ignored
    local.yaml                  # selected environment, open tabs, personal variable values
```

| File | What it holds |
|---|---|
| `sendrook.yaml` | The workspace manifest: id, name, `format_version`, global variables, settings and the order of the collections. |
| `collections/<name>/_collection.yaml` | A collection: id, name, auth, scripts, variables, headers and `order:` of its children. |
| `<folder>/_folder.yaml` | A folder inside a collection, with the same fields as a collection. |
| `<request>.req.yaml` | One request: method, URL, headers, body, auth, scripts, assertions and settings. |
| `environments/<name>.env.yaml` | One environment: id, name and its variables. |
| `.env` | Optional `KEY=value` pairs read by `{{process.env.KEY}}`. Git-ignored. |
| `.sendrook/local.yaml` | State of this machine only: the selected environment, open tabs and personal values of variables. Git-ignored. |

`sendrook init` and the app add `.sendrook/` and `.env` to the workspace `.gitignore`.

## Requests

Each request is one `.req.yaml` file. This one comes from the self-test workspace in the Sendrook repository:

```yaml
id: 01M9PBBEVBMXEKCGCQ3V7Z61P6
name: Health
method: GET
url: '{{baseUrl}}/health'
assertions:
- target:
    kind: status
  op: eq
  expected: '200'
```

Every item has an `id` (a ULID) that stays the same when you rename or move it. `{{baseUrl}}` is a variable. Variables come from the workspace, the collection, its folders and the selected environment; a folder overrides its collection, and the environment overrides them all.

Settings such as `timeout_ms`, `follow_redirects`, `verify_tls` or `proxy` can sit on the workspace, a collection, a folder or a request. The closest one wins.

## Order and names

- A folder is a directory plus its `_folder.yaml`. The order of its children is the `order:` list in that file, so dragging a request to a new position changes one file only. Files missing from `order:` come after the listed ones, sorted by name.
- A file name is the slug of the display name: `List users` becomes `list-users.req.yaml`. When two items in the same folder get the same slug, the second gets the suffix `-2` (`list-users-2.req.yaml`).
- Renaming a request renames its file, so Git sees a move.

## Secrets

A variable marked secret keeps its value in the system keychain; the YAML file holds only `value: ''`. On a machine without a keychain the values go to the encrypted file `.sendrook/secrets.age`. A secret value typed into the YAML by hand is ignored with a warning.

## Writing files

Sendrook writes every file the same way each time: fixed key order, LF line endings, UTF-8, a final newline, and `|` blocks for multi-line strings. Opening and saving a workspace without changes leaves every file byte for byte the same. Each write goes to a temporary file that is then renamed, so a file is never left half written.

When a file changes outside the app, for example after `git pull`, the app reloads it. If you have unsaved edits to the same request, it asks which version to keep.

## Format version

`sendrook.yaml` carries a `format_version`. A new workspace starts at `format_version: 1`, and the number goes up only when you save something that needs a newer format, such as a gRPC or MQTT request. This release reads and writes up to `format_version: 11`.

Every release reads every older version. A workspace saved by a newer Sendrook, with a version higher than this release knows, opens read-only with a warning, and nothing is written back to it.
