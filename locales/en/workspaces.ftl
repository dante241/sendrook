# Workspaces window: the recent workspaces in the sidebar, the selected one's settings on the right.

workspaces-title = Workspaces
workspaces-filter = Filter
workspaces-recent = Recent
workspaces-none = No recent workspaces
workspaces-no-match = No matches
workspaces-row-open = Open
workspaces-row-missing = Folder not found
workspaces-reveal = Show in Finder
workspaces-open = Open
workspaces-go-to-window = Go to Window

workspaces-missing-title = Folder not found
workspaces-missing-body = { $path } was moved, renamed or is on a disconnected drive. History and cookies for it are kept until you remove it.
workspaces-forget-missing = Remove from List
workspaces-locate = Locate…
workspaces-locate-pick = Locate the workspace folder

workspaces-general = General
workspaces-name = Name
workspaces-location = Location
workspaces-location-hint = Moving keeps history, cookies and secrets linked
workspaces-move = Move…
workspaces-move-pick = Choose where to move the workspace folder
workspaces-file-format = File format
workspaces-format = sendrook.yaml · format { $format } · { $requests ->
        [one] { $requests } request
       *[other] { $requests } requests
    } · { $envs ->
        [one] { $envs } environment
       *[other] { $envs } environments
    }

workspaces-defaults = Request defaults
workspaces-defaults-hint = Collections, folders and requests inherit these unless they override them.
workspaces-timeout = Timeout
workspaces-unit-ms = ms
workspaces-follow-redirects = Follow redirects
workspaces-verify-tls = Verify TLS certificates
workspaces-default-env = Default environment
workspaces-no-env = No Environment

workspaces-remove-group = Remove
workspaces-forget-title = Remove from Recent
workspaces-forget-hint = Files stay where they are. You can open the folder again later.
workspaces-forget = Remove
workspaces-trash-row = Move Workspace to Trash…
workspaces-trash-hint = Deletes the folder. Secrets and cookies for it are removed too.
workspaces-trash = Move to Trash…
workspaces-in-use = This workspace is open in a window. Close it there to move it to the Trash.
workspaces-trash-title = Move this workspace to the Trash?
workspaces-trash-message = The folder “{ $folder }” goes to the Trash. Its secrets in the keychain and its cookies are deleted for good and cannot be restored.
workspaces-trash-cancel = Cancel
workspaces-trash-confirm = Move to Trash
workspaces-files-git = Files and Git
workspaces-reload = Reload when files change on disk
workspaces-reload-hint = After git pull, branch switch or an edit in another editor
workspaces-file-change = If a changed file is open with unsaved edits
workspaces-file-change-default = Same as Settings
workspaces-data = Data on this Mac
workspaces-data-hint = Stored in the app's data folder, never in the workspace or Git.
workspaces-history = History
workspaces-history-summary = { $count ->
        [one] { $count } send
       *[other] { $count } sends
    } · { $bytes } · kept { $days ->
        [one] { $days } day
       *[other] { $days } days
    }
workspaces-history-off = History is off
workspaces-history-clear = Clear History…
workspaces-history-clear-title = Clear the history of this workspace?
workspaces-history-clear-message = Every recorded send of “{ $folder }” is deleted. This cannot be undone.
workspaces-history-clear-cancel = Cancel
workspaces-history-clear-confirm = Clear History
workspaces-untrusted-badge = Untrusted
workspaces-trust-group = Trust
