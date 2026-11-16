#!/usr/bin/env bash
# Capture the Sendrook window (or the whole screen, for popup menus) as PNG evidence.
#
# Usage: scripts/shot-window.sh <name> [--screen] [--pid <pid>] [--out <dir>]
#   <name>     output file name without extension
#   --screen   capture the whole main display (context menus are separate windows)
#   --pid      owner PID of the window (default: first on-screen window owned by
#              a process named "sendrook-app" or "Sendrook")
#   --out      output directory (default: current working directory)
# Output: <dir>/<name>.png
# Exit:   0 = non-empty file written; 2 = no matching window or Screen Recording
#         permission missing (no file left behind); 64 = usage error.
set -euo pipefail

usage() {
  echo "usage: $0 <name> [--screen] [--pid <pid>] [--out <dir>]" >&2
  exit 64
}

name=""
screen=0
pid=""
outdir="$PWD"
while [ $# -gt 0 ]; do
  case "$1" in
    --screen) screen=1 ;;
    --pid)
      [ $# -ge 2 ] || usage
      pid="$2"
      shift
      ;;
    --out)
      [ $# -ge 2 ] && [ -n "$2" ] || usage
      outdir="$2"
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

out="$outdir/$name.png"

# Prints the window ID of the largest on-screen layer-0 window owned by PID (or by a
# process named sendrook-app/Sendrook when PID is empty), or "none".
lookup() {
  osascript -l JavaScript - "$1" <<'JXA'
ObjC.import("CoreGraphics");
function run(argv) {
  var want = argv[0] ? parseInt(argv[0], 10) : 0;
  var opts = $.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements;
  var list = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(opts, $.kCGNullWindowID))) || [];
  var best = null, bestArea = 0;
  list.forEach(function (w) {
    if (w.kCGWindowLayer !== 0) return;
    var mine = want ? w.kCGWindowOwnerPID === want
                    : /^(sendrook-app|Sendrook)$/.test(w.kCGWindowOwnerName || "");
    if (!mine) return;
    var area = w.kCGWindowBounds.Width * w.kCGWindowBounds.Height;
    if (area > bestArea) { best = w.kCGWindowNumber; bestArea = area; }
  });
  return best === null ? "none" : String(best);
}
JXA
}

wid="$(lookup "$pid")"
if [ "$wid" = "none" ]; then
  echo "shot-window: no on-screen Sendrook window${pid:+ for pid $pid}" >&2
  exit 2
fi

# screencapture refuses to write a hidden or extension-less path, so captures go to
# <tmpdir>/<name>.png and are only moved into place when non-empty.
tmpdir="$(mktemp -d)"
tmp="$tmpdir/$name.png"
trap 'rm -rf "$tmpdir"' EXIT

# Screen Recording permission is decided by a trial capture of the window itself: without
# it screencapture writes nothing (or an empty file) for another process's window.
screencapture -x -o -t png -l "$wid" "$tmp" 2>/dev/null || true
if [ ! -s "$tmp" ]; then
  echo "shot-window: Screen Recording permission missing for this terminal (System Settings > Privacy & Security > Screen Recording)" >&2
  exit 2
fi
if [ "$screen" = 1 ]; then
  rm -f "$tmp"
  screencapture -x -t png -m "$tmp" || true
  if [ ! -s "$tmp" ]; then
    echo "shot-window: screencapture produced no image" >&2
    exit 2
  fi
fi

mkdir -p "$outdir"
mv "$tmp" "$out"
echo "$out"
