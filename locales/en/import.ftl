# Import sheet: pick files or folders, drop them or paste text, review the batch, then commit.

import-title = Import
import-pick = Choose Files…
import-text-label = Or paste a cURL command, collection or spec
import-preview-text = Preview
import-commit = Import
import-cancel = Cancel
import-steps = Import steps
import-step-source = Source
import-step-review = Review
import-step-done = Done
import-file-label = File
import-review-format = Format
import-review-contents = Contents
import-into = Import into
import-into-workspace = Workspace { $name }, new collections
import-into-path = { $parent } / { $name }
import-close = Done
import-done-hint = Undo it from the status bar or with ⌘Z.
import-done =
    { $count ->
        [one] Imported { $count } item
       *[other] Imported { $count } items
    }
import-undo = Undo
import-undo-env-kept = Undone; imported environments were kept
import-format-postman_collection = Postman v2.1
import-format-postman_environment = Postman env
import-format-postman_globals = Postman globals
import-format-insomnia4 = Insomnia v4
import-format-insomnia5 = Insomnia v5
import-format-open_api3 = OpenAPI 3
import-format-curl = cURL
import-hint = Nothing is written until you click Import
import-col-item = Item
import-col-requests = Requests
import-source-text = Pasted text
import-secrets = Secrets found
import-secrets-hint = { $platform ->
    [mac] Stored in the Keychain, never in the workspace files
   *[other] Stored in the system keyring, never in the workspace files
  }
import-secrets-to = { $platform ->
    [mac] { $count } → Keychain
   *[other] { $count } → keyring
  }
import-scripts-examples = Scripts and examples
import-scripts-examples-hint = { $scripts ->
    [one] 1 script kept with its request
   *[other] { $scripts } scripts kept with their requests
  } · { $examples ->
    [one] 1 saved response
   *[other] { $examples } saved responses
  }
import-warnings-count = { $count ->
    [one] 1 warning
   *[other] { $count } warnings
  }
import-warnings-hint = Every skipped or changed field is listed here with its location. Undo the whole import with ⌘Z.
import-no-warnings = Nothing was skipped or changed.
import-commit-requests = { $count ->
    [one] Import 1 Request
   *[other] Import { $count } Requests
  }

# Many sources at once: picked files and folders, a drop, the rows of the Review table.
import-format-bruno = Bruno
import-format-har = HAR 1.2
import-format-swagger2 = Swagger 2.0
import-format-plugin = { $label } (plugin)
import-title-files = { $count ->
    [one] Import 1 file
   *[other] Import { $count } files
  }
import-caption-dropped = { $platform ->
    [macos] Dropped from Finder · nothing is written until you click Import
   *[other] Dropped into the window · nothing is written until you click Import
  }
import-pick-folder = Choose Folder…
import-add-files = Add Files…
import-add-files-files = Files…
import-add-files-folder = Folder…
import-row-include = Include { $name }
import-row-folder = { $name }/ ({ $count } .bru)
import-row-environment = { $rename ->
    [none] Environment "{ $name }"
   *[other] Environment "{ $name }" → { $rename }
  }
import-row-globals = { $count ->
    [one] Globals · 1 variable
   *[other] Globals · { $count } variables
  }
import-warning-location = { $source } › { $location }
import-drop-title = Drop to import
import-drop-caption = { $count ->
    [1] { $name }
   *[other] { $count } files · { $name }, …
  }
