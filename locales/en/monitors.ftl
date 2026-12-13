# Monitors: the table and runs of the load test window, the monitor sheet, a recorded run, the failure
# card in the app and the system notification.

monitor-card-title = Monitor failed: { $name }
monitor-card-show-run = Show Run
monitor-card-mute = Mute 1 Hour
monitor-notify-title = Monitor failed: { $name }
monitor-notify-body = { $has_environment ->
        [no] { $target }
       *[other] { $target } ({ $environment })
    }: { $cause ->
        [tests_failed] { $failed_tests ->
            [one] { $failed_tests } test failed
           *[other] { $failed_tests } tests failed
        }
       *[other] { $cause }
    }, { $streak ->
        [one] failed { $streak } time
       *[other] failed { $streak } times in a row
    }

monitor-section-title = Monitors
monitor-section-caption = Run while Sendrook is open, or with cron + sendrook run
monitor-new = New Monitor…
monitor-empty = No monitors yet
monitor-col-monitor = Monitor
monitor-col-runs = Runs
monitor-col-schedule = Schedule
monitor-col-last = Last run
monitor-col-next = Next
monitor-col-notify = Notify
monitor-runs-target = { $target } · { $environment }
monitor-schedule-every = Every { $minutes } min
monitor-schedule-short = { $minutes } min
monitor-last-passed = Passed
monitor-last-failed = Failed { $time }
monitor-last-cancelled = Cancelled
monitor-last-never = Not run yet
monitor-notify-on = Notification
monitor-notify-off = Off
monitor-menu-edit = Edit

monitor-sheet-title-new = New Monitor
monitor-sheet-title-edit = Edit Monitor
monitor-sheet-name = Name
monitor-sheet-target = Target
monitor-sheet-environment = Environment
monitor-sheet-environment-none = No environment
monitor-sheet-schedule = Schedule
monitor-sheet-every = Every N min
monitor-sheet-cron = Cron
monitor-sheet-minutes = Minutes
monitor-sheet-cron-expr = Cron expression
monitor-sheet-notify = Notify
monitor-sheet-enabled = Enabled
monitor-sheet-drafts-note = Runs use unsaved changes in open windows
monitor-sheet-cancel = Cancel
monitor-sheet-save = Save
monitor-sheet-delete = Delete
monitor-delete-title = Delete monitor “{ $name }”?
monitor-delete-cancel = Cancel
monitor-delete-confirm = Delete

monitor-runs-title = Runs of { $name }
monitor-runs-empty = No runs yet
monitor-runs-col-started = Started
monitor-runs-col-outcome = Outcome
monitor-runs-col-duration = Duration
monitor-runs-col-passed = Passed
monitor-runs-col-failed = Failed
monitor-outcome-passed = Passed
monitor-outcome-failed = Failed
monitor-outcome-error = Error
monitor-outcome-cancelled = Cancelled

monitor-record = Recorded run
monitor-record-facts = { $environment } · { $started } · { $duration }
monitor-record-facts-noenv = { $started } · { $duration }
monitor-record-totals = { $passed } passed, { $failed } failed, { $errors ->
    [one] { $errors } error
   *[other] { $errors } errors
    }
monitor-record-not-passed = Items that did not pass
monitor-record-all-passed = Every item passed
