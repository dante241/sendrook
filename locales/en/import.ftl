# Import dialog: pick a file or paste text, preview the counts, then commit.

import-title = Import
import-pick = Choose file…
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
import-into-workspace = Workspace, new collection
import-into-path = { $parent } / { $name }
import-back = Back
import-close = Done
import-done-hint = Undo it from the status bar or with ⌘Z.
import-count-collections =
    { $count ->
        [one] { $count } collection
       *[other] { $count } collections
    }
import-count-folders =
    { $count ->
        [one] { $count } folder
       *[other] { $count } folders
    }
import-count-requests =
    { $count ->
        [one] { $count } request
       *[other] { $count } requests
    }
import-count-environments =
    { $count ->
        [one] { $count } environment
       *[other] { $count } environments
    }
import-count-globals =
    { $count ->
        [one] { $count } global variable
       *[other] { $count } global variables
    }
import-count-examples =
    { $count ->
        [one] { $count } example
       *[other] { $count } examples
    }
import-warnings-title = Warnings
import-done =
    { $count ->
        [one] Imported { $count } item
       *[other] Imported { $count } items
    }
import-undo = Undo
import-undo-env-kept = Undone; imported environments were kept
import-format-postman_collection = Postman collection
import-format-postman_environment = Postman environment
import-format-postman_globals = Postman globals
import-format-insomnia4 = Insomnia (v4)
import-format-insomnia5 = Insomnia (v5)
import-format-open_api3 = OpenAPI 3
import-format-curl = cURL command
