# Workspace switcher (sidebar head), New Workspace sheet, Welcome, and the question before switching.

workspace-switch-label = Switch workspace, { $name } open
workspace-switch-caption = Workspaces
workspace-switch-new = New Workspace…
workspace-switch-open = Open Folder…
workspace-switch-reveal = Show in Finder
workspace-switch-manage = Manage Workspaces…
workspace-switch-search = Search workspaces
workspace-switch-recent = Recent workspaces
workspace-switch-actions = Workspace actions
workspace-switch-none = No workspaces match
workspace-switch-missing = Folder not found
workspace-readonly = Read-only: this workspace was saved by a newer version of Sendrook, so changes cannot be saved.
workspace-pick-open = Choose a workspace folder
workspace-pick-location = Choose a folder for the new workspace
workspace-switch-title = Switch workspace?
workspace-switch-body =
    { $count ->
        [one] One request has unsaved changes.
       *[other] { $count } requests have unsaved changes.
    } Save them before switching, or switch and lose them.
workspace-switch-cancel = Cancel
workspace-switch-discard = Switch without saving
workspace-switch-save = Save and switch

workspace-new-title = New Workspace
workspace-new-subtitle = A workspace is a folder of YAML files. Put it in Git to share it.
workspace-new-name = Name
workspace-new-name-placeholder = orders-api
workspace-new-location = Location
workspace-new-location-hint = The folder is created inside
workspace-new-location-none = No folder chosen
workspace-new-choose = Choose…
workspace-new-start = Start with
workspace-new-template-empty = Empty
workspace-new-template-empty-desc = Just sendrook.yaml and one collection
workspace-new-template-demo = Demo requests
workspace-new-template-demo-desc = httpbin examples for every body type and auth
workspace-new-window = Open in a new window
workspace-new-cancel = Cancel
workspace-new-create = Create

workspace-welcome-title = Sendrook
workspace-welcome-version = Version { $version }
workspace-welcome-actions = Get started
workspace-welcome-new = New Workspace…
workspace-welcome-new-hint = An empty folder, or start from demo requests
workspace-welcome-open = Open Folder…
workspace-welcome-open-hint = Any folder with a sendrook.yaml
workspace-welcome-import = Import…
workspace-welcome-import-hint = Postman, Insomnia, OpenAPI, Swagger, Bruno, HAR, cURL
workspace-welcome-show = Show this window when Sendrook opens
workspace-welcome-recent = Recent workspaces
workspace-new-template-import = Import…
workspace-new-template-import-desc = Postman, Insomnia, OpenAPI, Bruno, HAR
workspace-new-git = Create a Git repository
workspace-new-git-hint = git init, first commit with the workspace files
workspace-new-git-missing = Git is not installed, so no repository can be created
workspace-new-gitignore = Add .gitignore
workspace-new-gitignore-off = Off: .gitignore still keeps .sendrook/ and .env out of Git
workspace-new-gitignore-hint = Keeps .env, local tab state and secrets out of Git
workspace-new-tree = Will create
workspace-new-tree-requests = { $count ->
    [one] (1 request)
   *[other] ({ $count } requests)
  }
workspace-new-tree-not-in-git = not in Git
workspace-new-tree-import = (collections from the file you pick)
workspace-not-trusted = · not trusted
