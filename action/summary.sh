#!/usr/bin/env bash
# Appends a Markdown summary of a `sendrook.run/1` report to $GITHUB_STEP_SUMMARY
# (stdout when unset). Usage: summary.sh <report.json>. Always exits 0.
set -u

report="${1:-}"
out="${GITHUB_STEP_SUMMARY:-/dev/stdout}"

if ! jq -e 'type == "object"' "$report" >/dev/null 2>&1; then
  printf '> Sendrook: no report (%s)\n' "$report" >>"$out"
  exit 0
fi

jq -r '
  def esc: gsub("[\r\n]+"; " ") | gsub("(?<c>[|\\[`])"; "\\\(.c)");
  def ms: (. / 1000 | floor | tostring) + " ms";
  [.iterations[]?.items[]? | select(.outcome != "passed")] as $bad
  | "## Sendrook run: \(.target.name | esc)",
    "",
    "| Requests | Passed | Failed | Errors | Tests passed | Tests failed | Duration |",
    "| ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    "| \(.totals.requests) | \(.totals.passed) | \(.totals.failed) | \(.totals.errors) | \(.totals.tests_passed) | \(.totals.tests_failed) | \(.duration_us | ms) |",
    (if .error then "", "> Error: \(.error.code)" else empty end),
    (if ($bad | length) > 0 then
       "", "### Failed", "",
       ($bad[] | "- \(.name | esc): \(([.tests[]? | select(.passed | not) | .name][0] // .error.code // .outcome) | esc)")
     else empty end),
    ""
' "$report" >>"$out" 2>/dev/null || printf '> Sendrook: no report (%s)\n' "$report" >>"$out"

exit 0
