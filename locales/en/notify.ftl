# Notifications: the status message with Undo, its warnings sheet and the error cards.
notify-undo = Undo
notify-undo-none = Nothing to undo
notify-details = Details
notify-dismiss = Dismiss
notify-close = Close
notify-warnings =
    { $count ->
        [one] { $count } warning
       *[other] { $count } warnings
    }
notify-moved-to-trash =
    { $count ->
        [one] { $count } request moved to Trash
       *[other] { $count } requests moved to Trash
    }
notify-env-deleted = Deleted environment { $name }
notify-example-deleted = Deleted example { $name }
notify-curl-imported = Imported the curl command
