Capture context (T19 converge round 2, 2026-11-16, macOS 26 / darwin 25.6, arm64,
code at 692a8fd; replaces the T17 captures)

browser/  24 PNG, 1280x800, shot directly at CSS viewport 1280x800 with DPR 1 (puppeteer
          setViewport deviceScaleFactor 1, no rescaling).
          Vite dev server `pnpm -C app/ui dev --port 5174` (5173 is held by another project),
          URL http://localhost:5174/?fixture=<screen>&theme=<light|dark>, captured 600 ms after
          <html data-fixture-ready>. `tabs`: mouse hovering the second tab; other screens:
          mouse parked at the bottom-right corner. Theme is forced by the fixture, not by the OS;
          the accent is the web fallback (no native accent in the browser). No wallpaper.
          All 24 md5 are pairwise distinct.
native/   11 PNG. Build: pnpm -C app/ui build && cargo build -p sendrook-app
          --features tauri/custom-protocol, run target/debug/sendrook-app (window 1280x800 pt at
          640,170 on a 5K display, scale 2). Workspace /tmp/srws "Demo API" (collection Users:
          GET List users with params page=1 and include_deactivated_accounts_and_roles=<long
          value> to exercise the ellipsis, POST Create user, DELETE Delete user; Create user
          and List users opened as permanent tabs by double-click); List users sent to a local
          python3 http.server (127.0.0.1:8765/users.json) so the viewer has a JSON body.
          Captured with scripts/shot-window.sh run inside Terminal.app (open -g -j -a Terminal
          x.command), because the omp/Ghostty shell has no effective Screen Recording grant.
          Screen unlocked throughout (CGSSessionScreenIsLocked = false).
          window-*, accent-changed, increase-contrast: window only (2560x1600, -o no shadow).
          window-min-light, window-min-vi, window-min-vi-scrolled: window resized to 800x500 pt
          via System Events, captured 3 s after the resize (1600x1000 PNG), Light appearance;
          -vi* with settings.json "language": "vi"; -vi-scrolled after 10 vertical wheel
          events (CGEventCreateScrollWheelEvent, line units, -5 each) over the sub-tab strip.
          Round 3 (T20 recheck, code at 4ba1a58): window-light, window-dark, window-min-light,
          window-min-vi, window-min-vi-scrolled retaken; the other native and browser PNG are
          from round 2 (692a8fd).
          menu-*: whole display (5120x2880, --screen); menus opened with cliclick right-click.
          Wallpaper: the desktop is fully covered by other app windows (Ghostty, editor), so
          menu-* show those windows around Sendrook, not a wallpaper.
          Appearance: Dark for all but window-light and window-min-* (System Events dark mode).
          Accent: system default (blue, no AppleAccentColor) for all but accent-changed
          (AppleAccentColor = 1 orange + AppleHighlightColor orange, picked up live via
          AppleColorPreferencesChangedNotification, no relaunch; a viewer word double-clicked
          to show the selection colour). window-light was taken before the accent change.
          increase-contrast: defaults com.apple.universalaccess increaseContrast = true (NSWorkspace
          reported accessibilityDisplayShouldIncreaseContrast = true), app relaunched, Dark.
          window-inactive: Finder activated, Dark.
          All settings restored afterwards: Dark, default accent, increaseContrast = 0, the app's
          settings.json copied back from a backup (language null, original recent workspaces).
