# Environments: the selector, the switch dialog and the Environments view.

env-none = No environment
env-select-label = Active environment
env-manage = Manage environments
env-manage-title = Environments
env-globals = Globals
env-add = Add environment
env-name-label = Environment name
env-rename = Rename
env-delete = Delete
env-variables = Variables of { $name }
env-active = Active environment
env-use = Use This Environment
env-in-use = In Use
env-color-label = Color
env-color-none = None
env-color-green = Green
env-color-amber = Amber
env-color-red = Red
env-deleted-warned = { $deleted }. { $warning }

# The environments view: scopes in the sidebar, the variable table and its cards.
env-scopes-label = Variable scopes
env-sec-environments = Environments
env-sec-collections = Collection variables
env-sec-sources = Other sources
env-active-badge = active
env-remove = Remove environment
env-empty-hint = Only globals so far.
env-new = New environment
env-filter-placeholder = Filter variables
env-filter-label = Filter variables by name or value
env-source-dotenv = Workspace .env
env-source-dotenv-note = not shared
env-source-os = System environment
env-source-readonly = read-only
env-source-empty = No variables here.
env-view-label = Show as
env-view-table = Table
env-view-yaml = YAML
env-duplicate = Duplicate
env-subtitle = { $count ->
    [one] 1 variable
   *[other] { $count } variables
  } · shared with the workspace
env-col-variable = Variable
env-col-shared = Shared value
env-col-shared-note = (in files)
env-col-local = Local value
env-col-local-note = (this device)
env-col-type = Type
env-col-enabled = Use { $name }
env-type-label = Type of { $name }
env-type-text = Text
env-type-secret-mac = Secret · Keychain
env-type-secret = Secret
env-type-prompt = Ask when sending
env-no-value = –
env-new-variable = New variable
env-local-label = Local value of { $name }
env-shared-label = Shared value of { $name }
env-key-label = Name of { $name }
env-var-secret-note = Secret variables never touch workspace files.
env-var-text-note = A local value stays on this device and wins over the shared one.
env-var-prompt-note = Asked each time a request using it is sent.
env-stored-in = Stored in
env-stored-keychain = macOS Keychain
env-stored-secret = System secret store
env-stored-file = Workspace file
env-used-by = Used by
env-used-count = { $count ->
    [one] 1 request
   *[other] { $count } requests
  }
env-value = Value
env-reveal = Reveal…
env-hide = Hide
env-show = Show
env-change = Change…
env-env-note = Saved in the environments folder of the workspace.
env-globals-note = Available in every environment.
env-name = Name
env-wins-title = Which value wins
env-wins-note = Later beats earlier, same as Postman.
env-layer-global = Global
env-layer-collection = Collection
env-layer-folder = Folder
env-layer-environment = Environment
env-layer-dotenv = .env
env-layer-prompt = Asked
env-undefined = Undefined variables
env-undefined-note = Kept as { $token } and flagged in the editor
env-undefined-level = Warning
