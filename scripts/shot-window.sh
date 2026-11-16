#!/usr/bin/env bash
# Capture the Sendrook window (or the whole screen, for popup menus) as PNG evidence.
#
# Usage: scripts/shot-window.sh <name> [--screen] [--pid <pid>]
#   <name>     output file name without extension
#   --screen   capture the whole main display (context menus are separate windows)
#   --pid      owner PID of the window (default: first on-screen window owned by
#              a process named "sendrook-app" or "Sendrook")
# Output: agents/planning/sendrook/phases/M1B-macos-polish/evidence/native/<name>.png
# Exit:   0 = non-empty file written; 2 = no matching window or Screen Recording
#         permission missing (no file left behind); 64 = usage error.
set -euo pipefail

usage() {
  echo "usage: $0 <name> [--screen] [--pid <pid>]" >&2
  exit 64
}

name=""
screen=0
pid=""
while [ $# -gt 0 ]; do
  case "$1" in
    --screen) screen=1 ;;
    --pid)
      [ $# -ge 2 ] || usage
      pid="$2"
      shift
      ;;
    -h | --help) usage ;;
    -*) usage ;;
    *)
      [ -z "$name" ] || usage
      name="$1"
      ;;
  esac
  shift
done
[ -n "$name" ] || usage
case "$name" in */* | .*) usage ;; esac
if [ -n "$pid" ] && ! [[ "$pid" =~ ^[0-9]+$ ]]; then usage; fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
outdir="$root/agents/planning/sendrook/phases/M1B-macos-polish/evidence/native"
out="$outdir/$name.png"

# Prints "<permission 0|1> <windowID|none>" for the largest on-screen layer-0
# window owned by PID (or by a process named sendrook-app/Sendrook when PID is empty).
# Without Screen Recording permission macOS strips kCGWindowName from every
# window of other processes, which is how permission is detected here.
lookup() {
  osascript -l JavaScript - "$1" <<'JXA'
ObjC.import("CoreGraphics");
function run(argv) {
  var want = argv[0] ? parseInt(argv[0], 10) : 0;
  var opts = $.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements;
  var list = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(opts, $.kCGNullWindowID))) || [];
  var permitted = list.some(function (w) { return w.kCGWindowName !== undefined; }) ? 1 : 0;
  var best = null, bestArea = 0;
  list.forEach(function (w) {
    if (w.kCGWindowLayer !== 0) return;
    var mine = want ? w.kCGWindowOwnerPID === want
                    : /^(sendrook-app|Sendrook)$/.test(w.kCGWindowOwnerName || "");
    if (!mine) return;
    var area = w.kCGWindowBounds.Width * w.kCGWindowBounds.Height;
    if (area > bestArea) { best = w.kCGWindowNumber; bestArea = area; }
  });
  return permitted + " " + (best === null ? "none" : best);
}
JXA
}

read -r permitted wid <<<"$(lookup "$pid")"

if [ "$wid" = "none" ]; then
  echo "shot-window: no on-screen Sendrook window${pid:+ for pid $pid}" >&2
  exit 2
fi
if [ "$permitted" != "1" ]; then
  echo "shot-window: Screen Recording permission missing for this terminal (System Settings > Privacy & Security > Screen Recording)" >&2
  exit 2
fi

mkdir -p "$outdir"
tmp="$(mktemp "$outdir/.$name.XXXXXX")"
trap 'rm -f "$tmp"' EXIT
if [ "$screen" = 1 ]; then
  screencapture -x -t png -m "$tmp"
else
  screencapture -x -o -t png -l "$wid" "$tmp"
fi
if [ ! -s "$tmp" ]; then
  echo "shot-window: screencapture produced no image" >&2
  exit 2
fi
mv "$tmp" "$out"
trap - EXIT
echo "$out"
