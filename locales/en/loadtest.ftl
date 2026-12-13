# Load test window: saved load tests, monitors and reports in the sidebar, the toolbar with the run
# state and Export, the setup bar, the stats and the latency chart.

loadtest-window = Load test
loadtest-title = Load test
loadtest-sidebar = Automation
loadtest-sidebar-tests = Load tests
loadtest-sidebar-monitors = Monitors
loadtest-sidebar-reports = Reports
loadtest-save = Save…
loadtest-tests-delete = Delete
loadtest-monitor-every = { $minutes } min

loadtest-save-title = Save load test
loadtest-save-name = Name
loadtest-save-cancel = Cancel
loadtest-save-confirm = Save

loadtest-target-workspace = Workspace “{ $name }”
loadtest-target-collection = Collection “{ $name }”
loadtest-target-folder = Folder “{ $name }”
loadtest-target-request = Request “{ $name }”
loadtest-subtitle = { $target } · { $environment }
loadtest-subtitle-finished = { $target } · { $environment } · finished { $time }
loadtest-subtitle-finished-noenv = { $target } · finished { $time }
loadtest-subtitle-stopped = { $target } · { $environment } · stopped { $time }
loadtest-subtitle-stopped-noenv = { $target } · stopped { $time }
loadtest-running = running { $elapsed } / { $duration }

loadtest-export = Export
loadtest-export-html = HTML report
loadtest-export-json = JSON results
loadtest-export-save = Export load test results
loadtest-start = Start
loadtest-stop = Stop

loadtest-setup-vus = Virtual users
loadtest-setup-rps = Target
loadtest-setup-rps-unit = req/s
loadtest-setup-duration = Duration
loadtest-setup-ramp-up = Ramp-up
loadtest-setup-env = Environment
loadtest-env-none = No environment
loadtest-remote-warning = Target is not localhost

loadtest-empty = Press Start to see latency, throughput and errors
loadtest-stats = Load test results
loadtest-stats-p50 = p50
loadtest-stats-p95 = p95
loadtest-stats-p99 = p99
loadtest-stats-throughput = Throughput
loadtest-stats-errors = Errors
loadtest-stats-rps = { $rps } /s
loadtest-latency = Latency
loadtest-chart-label = Latency: p50 { $p50 } ms, p95 { $p95 } ms, p99 { $p99 } ms
loadtest-chart-seconds = { $n } s
