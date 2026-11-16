# Session console panel: filter bar, entry list, entry detail and announcements.

console-panel-label = Console
console-filter-label = Filter console entries
console-filter-placeholder = Filter by name, method, URL or error code
console-outcome-label = Outcome
console-outcome-any = All outcomes
console-outcome-completed = Completed
console-outcome-failed = Failed
console-outcome-cancelled = Cancelled
console-outcome-running = Running
console-level-label = Level
console-level-any = All levels
console-level-error = Errors
console-level-warn = Warnings
console-level-info = Info
console-count = { $shown } / { $total }
console-copy = Copy entry
console-copy-filtered = Copy shown entries
console-clear = Clear console
console-close = Close console
console-evicted = { $count ->
    [one] { $count } older entry was dropped to stay within the console limit
   *[other] { $count } older entries were dropped to stay within the console limit
    }
console-empty = No requests sent yet in this session
console-empty-filtered = No entries match the filter
console-list-label = Console entries
console-detail-label = Entry detail
console-select-hint = Select an entry to see what was sent and received
console-truncated = This entry was shortened to fit the console limit
console-request = Request
console-response = Response
console-not-sent = The request did not reach the network
console-preview-omitted = Body not shown ({ $size })
console-live-new = { $count ->
    [one] { $count } console entry
   *[other] { $count } console entries
    }
