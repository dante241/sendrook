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
cli-send-trust = Run the scripts of this workspace for this send even if it is not trusted (the trust is not saved)
cli-format = Output format: human (default) or json (one machine-readable JSON document on stdout)
cli-cancelled = Cancelled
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
