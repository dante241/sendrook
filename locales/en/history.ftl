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
