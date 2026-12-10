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
notify-curl-imported = Pasted cURL converted: { $method }, { $headers ->
        [one] { $headers } header
       *[other] { $headers } headers
    }, { $body ->
        [json] JSON body
        [text] text body
        [form] form body
        [multipart] multipart body
        [binary] file body
       *[none] no body
    }
notify-open-settings = Open Settings…
notify-cert-unreadable = Can’t read the client certificate
