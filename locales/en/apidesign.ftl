# API Design window: the Specs sidebar (new, rename, move to the trash), the toolbar with the spec's
# name, its lint summary, the Editor / Docs Preview switch and Sync Collection.

apidesign-window-title = API Design
apidesign-specs = Specs
apidesign-spec-new = New Spec
apidesign-spec-new-title = New spec
apidesign-spec-name = Name
apidesign-spec-create = Create
apidesign-spec-cancel = Cancel
apidesign-spec-rename = Rename…
apidesign-spec-rename-title = Rename spec
apidesign-spec-rename-ok = Rename
apidesign-spec-delete = Move to Trash
apidesign-spec-delete-title = Move spec to the Trash
apidesign-spec-delete-confirm = Move { $name } to the Trash?
apidesign-spec-count = { $count ->
    [one] { $count } problem
   *[other] { $count } problems
  }
apidesign-empty-title = No specs yet
apidesign-empty-body = Create an OpenAPI spec in the specs folder of this workspace.
apidesign-view = View
apidesign-view-editor = Editor
apidesign-view-docs = Docs Preview
apidesign-sync = Sync Collection…
apidesign-sync-stale = The spec changed since the last sync
apidesign-subtitle = OpenAPI { $version } · { $paths ->
        [one] { $paths } path
       *[other] { $paths } paths
    } · { $warnings ->
        [one] { $warnings } warning
       *[other] { $warnings } warnings
    }, { $errors ->
        [one] { $errors } error
       *[other] { $errors } errors
    }
apidesign-subtitle-invalid = Not an OpenAPI document
