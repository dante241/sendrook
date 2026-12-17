cli-about = Sendrook API client
cli-usage = Usage:
cli-heading-commands = Commands
cli-heading-arguments = Arguments
cli-heading-options = Options
cli-help = Print help
cli-version = Print version
cli-lang = Language of messages, e.g. en or vi (default: LC_ALL, then LANG)
cli-init-about = Create a new workspace in a directory
cli-init-dir = Directory of the new workspace
cli-init-name = Workspace name (default: the directory name)
cli-send-about = Send one .req.yaml request and print the response body
cli-send-file = Request file (.req.yaml)
cli-send-include = Print the status line and headers before the body
cli-send-timing = Print a timing breakdown to stderr
cli-send-env = Environment to use, by name or id (default: the active environment)
cli-send-var = Set a variable for this send, KEY=VALUE; repeatable, the last one wins
cli-send-var-invalid = expected KEY=VALUE with a non-empty KEY
cli-send-env-file = Read variables from a dotenv file; they override the environment
cli-send-strict = Fail without sending when a template has a warning
cli-send-cookie-jar = Load cookies from this JSON file before the send and save them back after it (a missing file is an empty jar)
cli-send-cacert = Also trust the CA certificates in this PEM file; repeatable
cli-send-trust = Run the scripts and local MCP server commands of this workspace for this send even if it is not trusted (the trust is not saved)
cli-format = Output format: human (default) or json (one machine-readable JSON document on stdout)
cli-cancelled = Cancelled
cli-grpc-status-message = Status message: { $message }
cli-io = Write failed: { $message }
cli-cookie_jar = Cannot read or write the cookie jar { $path }: { $message }
cli-timing-dns = dns
cli-timing-connect = connect
cli-timing-tls = tls
cli-timing-ttfb = ttfb
cli-timing-download = download
cli-timing-total = total
cli-timing-ms = { $ms } ms
cli-help-import = Import Postman, Insomnia, OpenAPI 3, Swagger 2.0, Bruno, HAR or curl files and folders into a workspace
cli-import-paths = Files or folders to import
cli-import-workspace = Workspace directory to import into
cli-import-dry-run = Only print what would be imported; change nothing
cli-import-source = { $name } ({ $format }): { $collections } { $collections ->
        [one] collection
       *[other] collections
    }, { $folders } { $folders ->
        [one] folder
       *[other] folders
    }, { $requests } { $requests ->
        [one] request
       *[other] requests
    }, { $environments } { $environments ->
        [one] environment
       *[other] environments
    }, { $examples } { $examples ->
        [one] example
       *[other] examples
    }
cli-help-export = Export a request as code, or a collection or folder as a Postman collection, HAR or OpenAPI 3 document (Bruno and Swagger 2.0 are import only)
cli-export-path = Request file (.req.yaml), or collection or folder directory
cli-export-as = Output format
cli-export-env = Environment for the snippet, by name or id (default: the active environment)
cli-export-output = Write to this file instead of stdout
cli-export-written = Written to { $path }
cli-test-pass = [test] pass { $name }
cli-test-fail = [test] fail { $name }: { $error }
cli-run-about = Run a workspace, collection, folder or request and report the results (exit code 0 passed, 1 test failed, 2 error, 130 cancelled)
cli-run-path = Workspace folder, collection or folder directory, or request file (.req.yaml)
cli-run-env = Environment to use, by name or id (default: the active environment)
cli-run-iterations = Number of iterations, at least 1 (default: one per data row, else 1)
cli-run-data = CSV or JSON data file; each row is the data of one iteration
cli-run-delay-request = Wait this many milliseconds between requests
cli-run-bail = Stop at the first failed test or error
cli-run-folder = Run only this folder (by name); repeatable
cli-run-trust = Run the scripts of this workspace for this run even if it is not trusted (the trust is not saved)
cli-run-reporter = Report files to write, comma separated: junit, json, html
cli-run-reporter-junit-export = Write the JUnit XML report to this file (default: sendrook-reports/<target>-<time>.xml)
cli-run-reporter-json-export = Write the JSON report to this file (default: sendrook-reports/<target>-<time>.json)
cli-run-reporter-html-export = Write the HTML report to this file (default: sendrook-reports/<target>-<time>.html)
cli-run-iteration = Iteration { $index }/{ $count }
cli-run-item = { $name }  { $method } { $status } { $reason }  { $ms } ms
cli-run-item-error = { $name }  { $method } failed
cli-run-summary = { $requests } { $requests ->
        [one] request
       *[other] requests
    }: { $passed } passed, { $failed } failed, { $errors } { $errors ->
        [one] error
       *[other] errors
    }, { $skipped } skipped; { $tests } { $tests ->
        [one] test
       *[other] tests
    }, { $tests_failed } failed; { $ms } ms
cli-run-report-written = Report written to { $path }
cli-load-about = Load test a collection, folder or request: virtual users send it for a while; prints a line per second and a summary (exit code 0 done, 1 threshold failed, 2 error, 130 cancelled)
cli-load-path = Workspace folder, collection or folder directory, or request file (.req.yaml)
cli-load-folder = Load only this folder (by name); repeatable
cli-load-env = Environment to use, by name or id (default: the active environment)
cli-load-var = Set a variable for this load test, KEY=VALUE; repeatable, the last one wins
cli-load-env-file = Read variables from a dotenv file; they override the environment
cli-load-vus = Number of virtual users (at most 100 without --no-limits)
cli-load-rps = Target requests per second over all users (at most 500 without --no-limits; default: as fast as the users go)
cli-load-duration = How long to send, e.g. 30s, 2m, 1m30s (at most 10m without --no-limits)
cli-load-ramp-up = Time over which the users start, at most the duration
cli-load-no-limits = Allow more users, requests per second and time than the default caps
cli-load-max-error-rate = Fail (exit code 1) when the error rate is above this percentage, e.g. 1 or 1%
cli-load-max-p95 = Fail (exit code 1) when the 95th percentile latency is above this duration, e.g. 500ms
cli-load-reporter = Report files to write, comma separated: json, html
cli-load-reporter-json-export = Write the JSON report to this file (default: sendrook-reports/<target>-load-<time>.json)
cli-load-reporter-html-export = Write the HTML report to this file (default: sendrook-reports/<target>-load-<time>.html)
cli-load-tick = { $second }s  { $requests } req  { $errors } err  p95 { $p95 } ms  { $vus } VU
cli-load-summary-requests = Requests: { $requests } ({ $rps } req/s)
cli-load-summary-errors = Errors: { $errors } ({ $rate } %)
cli-load-summary-latency = Latency: p50 { $p50 } ms, p95 { $p95 } ms, p99 { $p99 } ms
cli-load-summary-dropped = Dropped: { $dropped }
cli-load-threshold-error-rate = Threshold error rate: { $actual } % (max { $limit } %) { $passed ->
        [yes] passed
       *[no] failed
    }
cli-load-threshold-p95 = Threshold p95: { $actual } ms (max { $limit } ms) { $passed ->
        [yes] passed
       *[no] failed
    }
cli-mock-about = Serve a mock server of an OpenAPI spec or of a collection's saved examples on 127.0.0.1 until Ctrl-C (exit code 0 stopped, 2 could not start)
cli-mock-spec-path = OpenAPI spec file in the workspace's specs/ folder
cli-mock-collection = Serve the saved examples of this collection, by name or id (with a spec: instead of the collections linked to it)
cli-mock-port = Port on 127.0.0.1 (default 4010; 0 picks a free port)
cli-mock-latency = Delay before every response, in milliseconds (0 to 60000)
cli-mock-error-rate = Percentage of requests answered with an injected 500 error (0 to 100, for example 5 or 5%)
cli-mock-seed = Seed of the error draws, for a repeatable sequence
cli-mock-listening = Mock server listening on { $url } ({ $operations ->
    [one] { $operations } operation
   *[other] { $operations } operations
  }, { $examples ->
    [one] { $examples } example
   *[other] { $examples } examples
  })
cli-mock-hit = { $method } { $path } { $status } ({ $source }, { $ms } ms)
cli-mock-reload = Reloaded: { $operations ->
    [one] { $operations } operation
   *[other] { $operations } operations
  }, { $examples ->
    [one] { $examples } example
   *[other] { $examples } examples
  }
cli-mock-reload-failed = Reload failed, still serving the previous version: { $error }
cli-mock-stopped = Mock server stopped
cli-mock-source-example = example { $name }
cli-mock-source-spec-example = spec example
cli-mock-source-generated = generated
cli-mock-source-injected = injected error
cli-mock-source-no-route = no matching route
cli-mock-source-method-not-allowed = method not allowed
cli-mock-source-no-response = no matching response
cli-mock-source-preflight = CORS preflight

cli-mcp-about = Serve Sendrook to AI apps over stdio (MCP)
cli-mcp-path = Workspace folder used when the app is not running
cli-mcp-fallback = Serving read-only tools for { $root }
