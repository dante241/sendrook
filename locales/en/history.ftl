# History: the list in the sidebar.

history-list-label = Sent requests
history-today = Today
history-yesterday = Yesterday
history-empty = No requests sent yet
history-empty-hint = Every request you send appears here.
history-no-match = No sent request matches “{ $query }”
history-footer = { $days ->
    [one] { $days } day
   *[other] { $days } days
  } · { $entries ->
    [one] { $entries } entry
   *[other] { $entries } entries
  } · secrets masked

# History: the stored send in the content area and its toolbar.

history-subtitle = { $time } · { $env } · { $status } { $reason } · { $ms } ms
history-subtitle-failed = { $time } · { $env } · { $code }
history-no-environment = No environment
history-view-label = Sent request
history-view-empty = Pick a sent request to see it here.
history-mode = Show
history-mode-request = Request
history-mode-response = Response
history-mode-compare = Compare
history-open = Open
history-open-hint = Open as an unsaved request in a new tab
history-save = Save to Collection…
history-redacted-note = Secrets were masked before this request was stored: masked values read ***.
history-request-headers = Headers
history-request-body = Body
history-request-no-body = No body
history-request-file = File { $path }
history-request-cut = The body was cut when it was stored.
history-error-title = The request could not be sent
history-saved = Saved { $name }
history-opened = Opened { $name } as an unsaved request

# History: the Save to Collection sheet.

history-stc-title = Save to Collection
history-stc-parent = Collection or folder
history-stc-name = Name
history-stc-save = Save
history-stc-cancel = Cancel
history-stc-no-collection = There is no collection to save into yet. Create one first.

# The data folder, reported once at start-up.

app-data-dir-moved = Data folder moved to { $path }
app-data-dir-warning = { $count ->
    [one] The data folder needs attention
   *[other] The data folder needs attention ({ $count } issues)
  }
