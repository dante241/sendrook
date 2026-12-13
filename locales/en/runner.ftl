# Runner window: the run setup in the sidebar (order, environment, iterations, delay, data file,
# stop on first failure, unsaved drafts) and the matching CLI command.

runner-title = Runner
runner-setup = Run setup
runner-order-title = Run order · drag to reorder
runner-order-drag = Drag to change the run order

runner-unsaved-notice = { $count ->
        [one] { $count } request has unsaved changes; the run uses it
       *[other] { $count } requests have unsaved changes; the run uses them
    }
runner-unsaved-dot = Unsaved changes
runner-save-all = Save All

runner-env = Environment
runner-env-none = No environment
runner-iterations = Iterations
runner-iterations-invalid = Enter a whole number, 1 or more
runner-delay = Delay
runner-delay-unit = ms
runner-delay-invalid = Enter a whole number of milliseconds, 0 or more
runner-data = Data file
runner-data-rows = { $name } · { $rows ->
        [one] { $rows } row
       *[other] { $rows } rows
    }
runner-data-choose = Choose…
runner-data-clear = Clear
runner-data-pick = Choose a CSV or JSON data file
runner-data-filter = Data files
runner-stop-on-failure = Stop on first failure

runner-ci-title = Same run in CI
runner-ci-subset-note = The CLI runs every request of the target in tree order, not only the ticked ones in your order.

runner-retarget-title = Stop the run?
runner-retarget-message = A run is going. Stop it and switch the Runner to the new target?
runner-retarget-ok = Stop and Switch
runner-retarget-cancel = Keep Running

# Running and results: toolbar, summary, results table, detail card, export and the sent request.
runner-run = Run
runner-run-again = Run Again
runner-stop = Stop
runner-results-title = Run “{ $name }”
runner-results-finished = Finished { $time } · { $duration } · { $count ->
    [one] { $count } iteration
   *[other] { $count } iterations
  }
runner-results-running = Running…
runner-filter = Show
runner-filter-all = All
runner-filter-failed = Failed
runner-export = Export
runner-export-junit = JUnit XML
runner-export-json = JSON results
runner-export-html = HTML report
runner-export-save = Save the run report
runner-progress = { $done }/{ $total }
runner-progress-label = Requests sent
runner-summary-passed = { $count } passed
runner-summary-failed = { $count } failed
runner-summary-avg = avg { $duration }
runner-summary-ratio = { $percent } percent passed
runner-col-request = Request
runner-col-status = Status
runner-col-time = Time
runner-col-tests = Tests
runner-iteration = Iteration { $number }
runner-item-passed = Passed
runner-item-failed = Failed
runner-item-error = Error
runner-item-sending = Sending
runner-item-not-run = not run
runner-item-skipped = Skipped
runner-empty = Run to see results
runner-failed-empty = Nothing failed in this run
runner-banner-cancelled = You stopped the run. The requests it did not send show as not run.
runner-banner-stopped = The run stopped at the first failure.
runner-banner-error = The run ended with an error. The requests it did not send show as not run.
runner-detail-title = { $name } · iteration { $number }
runner-detail-console = console:
runner-open-request = Open Request
runner-show-sent = Show Sent Request
runner-sent-title = Sent request
runner-sent-no-body = A run keeps no request bodies.
runner-sent-close = Close
