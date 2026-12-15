# Extensions window: themes and templates in the sidebar, the selected one on the right.

extensions-window-title = Extensions
extensions-section-themes = Themes
extensions-section-templates = Templates
extensions-badge-request = request
extensions-badge-snippet = snippet
extensions-install = Install from File…
extensions-templates-empty = Open a workspace to manage its templates
extensions-templates-none = Save a request as a template to see it here
extensions-cancel = Cancel

# Theme detail
extensions-theme-modes = { $modes ->
    [both] Light and Dark
    [dark] Dark only
   *[light] Light only
  }
extensions-theme-subtitle = Theme · { $modes } · { $source }
extensions-theme-builtin = Built-in
extensions-use-theme = Use Theme
extensions-in-use = In Use
extensions-export = Export…
extensions-export-title = Export Theme
extensions-remove = Remove
extensions-remove-title = Remove “{ $name }”?
extensions-remove-message = The theme file moves to the Trash. If it is in use, Sendrook Default takes its place.
extensions-remove-confirm = Remove Theme
extensions-gallery = Themes
extensions-import-theme = Import Theme…
extensions-theme-file-title = Choose a Theme File
extensions-theme-file-filter = Sendrook theme

# Theme file preview before it is installed
extensions-preview-title = Install “{ $name }”?
extensions-preview-author = By { $author }
extensions-preview-replaces = A theme with this name is installed: Replace overwrites it, Install keeps both.
extensions-preview-warnings = Warnings
extensions-preview-install = Install
extensions-preview-replace = Replace
extensions-preview-failed = The theme file could not be opened

# Template detail
extensions-template-subtitle = { $kind ->
    [snippet] Snippet
   *[request] Request template
  } · { $path } · { $workspace }
extensions-template-headers = Headers
extensions-template-body = Body
extensions-template-rename = Rename…
extensions-template-rename-title = Rename Template
extensions-template-name = Name
extensions-template-rename-ok = Rename
extensions-template-delete = Delete
extensions-template-delete-title = Delete “{ $name }”?
extensions-template-delete-message = The template file moves to the Trash.
extensions-template-delete-confirm = Delete Template
