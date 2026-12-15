#!/bin/bash
# Re-renders every artboard used by screens.json from its docs/design/sendrook-ui/source/<Artboard>.dc.html
# into refs/<Artboard>.png: headless Chrome, device scale factor 1, at the canvas.json board size, with the
# minimal dc runtime in dc-runtime.js (data-props defaults, dc-import props). Run on macOS (SF present).
# Refs render with `flush=1` (flush-sidebar.css): the sidebar flush like the app's, so the content column starts at
# the app's x. Each export is also rendered plain (as designed) into a temp file, only for its sanity line.
# A variant ref (VARIANTS below) renders another artboard's source with a dc-runtime query, e.g. SettingsData is
# Settings.dc.html opened on its Data section; it has no export, so no sanity line compares it.
# GraphQL, GraphQLDark, Realtime and RealtimeDark each have their own source (dark included), so they need no
# variant: `render-refs.sh GraphQL GraphQLDark Realtime RealtimeDark` reproduces their refs from screens.json.
# ApiDesignDark is ApiDesign.dc.html with dark=true: `render-refs.sh ApiDesign ApiDesignDark` reproduces both refs.
# ExtensionsDark is Extensions.dc.html with dark=true: `render-refs.sh Extensions ExtensionsDark` reproduces both refs.
# Usage: tools/fidelity/render-refs.sh [Artboard ...]   (default: every artboard of screens.json)
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
SRC="$ROOT/docs/design/sendrook-ui"
CHROME=${CHROME_PATH:-"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"}
PORT=${PORT:-5261}
# A stale server on the port would serve other (or deleted) files and every ref would be blank.
if lsof -ti "tcp:$PORT" -sTCP:LISTEN >/dev/null 2>&1; then echo "port $PORT is in use (PORT=N for another)" >&2; exit 1; fi
TMP=$(mktemp -d)
# The python.org python3 is a launcher that runs Python.app as another process, so stop whatever listens on
# the port (free before the start, so it is this script's server).
trap 'kill $SERVER $(lsof -ti "tcp:$PORT" -sTCP:LISTEN) 2>/dev/null || true; wait $SERVER 2>/dev/null || true; rm -rf "$TMP"' EXIT
cp "$SRC"/source/*.dc.html "$TMP"/ && cp "$SRC/tokens/mac.css" "$TMP"/ && cp "$HERE/dc-runtime.js" "$TMP/support.js" \
  && cp "$HERE/flush-sidebar.css" "$TMP"/
(cd "$TMP" && exec python3 -m http.server "$PORT" --bind 127.0.0.1 >/dev/null 2>&1) &
SERVER=$!
sleep 1
python3 - "$ROOT" "$@" > "$TMP/list" <<'PY'
import json, re, sys
root, only = sys.argv[1], set(sys.argv[2:])
boards = json.load(open(f'{root}/docs/design/sendrook-ui/source/canvas.json'))['boards']
VARIANTS = {'SettingsData': ('Settings', 'state.t=data'), 'SettingsDataDark': ('SettingsDark', 'state.t=data'),
            'LoadTestDark': ('LoadTest', 'dark=true'), 'ApiDesignDark': ('ApiDesign', 'dark=true'),
            'ExtensionsDark': ('Extensions', 'dark=true')}
seen = []
for p in json.load(open(f'{root}/tools/fidelity/screens.json')):
    a = re.search(r'([A-Za-z]+)\.png$', p['artboard']).group(1)
    if a not in seen and (not only or a in only):
        seen.append(a)
        src, query = VARIANTS.get(a, (a, ''))
        board = boards[src + '.dc.html']
        print(a, board['w'], board['h'], f'{src}.dc.html?{query}&flush=1' if query else f'{src}.dc.html?flush=1',
              'variant' if query else 'export')
PY
# shot <artboard> <url path> <png>
shot() {
  # WorkspaceSettings overflows its board; the original export kept the page scrollbar, so the ref does too
  # (a classic one: newer Chrome draws overlay scrollbars, which the export does not have).
  local bars=--hide-scrollbars; [ "$1" = WorkspaceSettings ] && bars=--disable-features=OverlayScrollbar
  rm -rf "$TMP/chrome-$1"
  # Compositor stages run on virtual time: without it a fading sheet, menu or overlay is sometimes shot mid-fade.
  "$CHROME" --headless=new --disable-gpu --run-all-compositor-stages-before-draw $bars --force-device-scale-factor=1 --window-size="$w,$h" \
    --virtual-time-budget=6000 --user-data-dir="$TMP/chrome-$1" --screenshot="$3" \
    "http://127.0.0.1:$PORT/$2" >/dev/null 2>&1
}
while read -r art w h page kind; do
  shot "$art" "$page" "$HERE/refs/$art.png"
  [ "$kind" = variant ] && { echo "$art (variant: $page, no export to compare)"; continue; }
  # Sanity: the original export against the plain render (text rendering differs; layout should not).
  shot "$art" "${page%%\?*}" "$TMP/plain.png"
  python3 -c 'import sys; sys.path.insert(0, sys.argv[1]); import compare as C
a, b = C.load_rgb(sys.argv[2]), C.load_rgb(sys.argv[3])
p, s, _ = C.score(a, b, C.np.zeros(a.shape[:2], bool))
print(f"{sys.argv[4]:<20} {p:6.2f} %  SSIM {s:.3f}")' "$HERE" "$SRC/screens/$art.png" "$TMP/plain.png" "$art"
done < "$TMP/list"
