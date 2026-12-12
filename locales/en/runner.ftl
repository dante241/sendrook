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
