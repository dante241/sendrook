Capture context (T12, 2026-11-16, macOS 26 / darwin 25.6, arm64)

browser/  24 PNG, 1600x1000 (1280x800 CSS viewport at DPR 1.25), Vite dev server on port 5174,
          URL http://localhost:5174/?fixture=<screen>&theme=<light|dark>, captured after
          <html data-fixture-ready>. Theme is forced by the fixture, not by the OS; the accent
          is the web fallback (no native accent in the browser). No wallpaper (browser viewport).
native/   9 PNG, 2026-11-16 15:02-15:10. Build: pnpm -C app/ui build && cargo build -p sendrook-app
          --features tauri/custom-protocol, run target/debug/sendrook-app (window 1280x800 pt at
          640,170 on a 5K display, scale 2). Workspace /tmp/srws "Demo API" (collection Users:
          GET List users, POST Create user, DELETE Delete user); List users sent to a local
          python3 http.server (127.0.0.1:8765/users.json) so the viewer has a JSON body.
          Captured with scripts/shot-window.sh run inside Terminal.app (open -g -j -a Terminal
          x.command), because the omp/Ghostty shell has no effective Screen Recording grant.
          window-*, accent-changed, increase-contrast: window only (2560x1600, -o no shadow).
          menu-*: whole display (5120x2880, --screen); menus opened with cliclick right-click.
          Wallpaper: the user's desktop is fully covered by other app windows (Ghostty, editor),
          so menu-* show those windows around Sendrook, not a wallpaper.
          Appearance: Dark for all but window-light (System Events dark mode = false).
          Accent: system default (multicolour/blue, no AppleAccentColor) for all but
          accent-changed (AppleAccentColor = 1 orange + AppleHighlightColor orange, picked up live
          via AppleColorPreferencesChangedNotification, no relaunch).
          increase-contrast: defaults com.apple.universalaccess increaseContrast = true (NSWorkspace
          reported accessibilityDisplayShouldIncreaseContrast = true), app relaunched, Dark.
          window-inactive: Finder activated, Dark. All settings restored afterwards (Dark,
          default accent, increaseContrast = 0).
