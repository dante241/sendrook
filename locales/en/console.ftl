# Session console panel: kind switch, filter field, entry log, entry detail and announcements.

console-panel-label = Console
console-kind-label = Show
console-kind-all = All
console-kind-requests = Requests
console-kind-scripts = Scripts
console-kind-errors = Errors
console-filter-label = Filter console by name, method, URL, error code or script log
console-filter-placeholder = Filter
console-outcome-completed = Completed
console-outcome-failed = Failed
console-outcome-cancelled = Cancelled
console-outcome-running = Running
console-count = { $shown } / { $total }
console-copy = Copy entry
console-copy-filtered = Copy shown entries
console-clear = Clear console
console-clear-short = Clear
console-evicted = { $count ->
    [one] { $count } older entry was dropped to stay within the console limit
   *[other] { $count } older entries were dropped to stay within the console limit
    }
console-empty = No requests sent yet in this session
console-empty-filtered = No entries match the filter
console-empty-scripts = No script logs in this session
console-script-tag = [script]
console-list-label = Console entries
console-detail-label = Entry detail
console-truncated = This entry was shortened to fit the console limit
console-request = Request
console-response = Response
console-not-sent = The request did not reach the network
console-preview-omitted = Body not shown ({ $size })
console-live-new = { $count ->
    [one] { $count } console entry
   *[other] { $count } console entries
    }
