# Colour themes

Theme files (`sendrook.theme/1`) change the app's colours and fonts. The engine reads, checks, stores and picks them (`crates/engine/src/themes.rs` + `themes/parse.rs`); the app forwards the theme in use and sets the native window chrome; the UI only writes the colours it is given onto `<html>` (it never parses a theme file). Types: `crates/model/src/color_theme.rs`. Where a user meets them: Settings › Appearance › Theme and the Extensions window ([ui.md](ui.md#extensions-window), [app.md](app.md#extensions-window)).

## Theme file
JSON, UTF-8, at most `THEME_FILE_LIMIT` (65 536 bytes; larger → `color_theme.too_large {bytes, max}`). File name ends in `THEME_FILE_EXT` (`.sendrook-theme.json`).
```json
{
  "schema": "sendrook.theme/1",
  "name": "Frost",
  "author": "Ada",
  "light": { "colors": { "bg": "#f8fafc", "fg": "#0f172a", "accent": "#0369a1" },
             "fonts": { "ui": ["Inter", "Helvetica Neue"], "mono": ["JetBrains Mono"] } },
  "dark":  { "colors": { "bg": "#0f172a", "fg": "#e2e8f0" } }
}
```
- `schema` must equal `THEME_SCHEMA` (`sendrook.theme/1`, else `color_theme.schema_unsupported {schema}`); `name` must be non-blank after trim (`color_theme.name_missing`); `author` optional; at least one of `light` / `dark` (`color_theme.no_variant`). Unknown top-level keys are ignored silently. A JSON syntax error → `color_theme.syntax {line, column}`.
- Model: `ThemeDef { schema, name, author, light, dark }`, `ThemeVariant { colors: BTreeMap<String, String>, fonts: ThemeFonts { ui, mono } }`. `None` / empty parts are not written.
- **Colour keys** = `THEME_COLOR_KEYS` (token names without `--`, 30): `bg bg-2 bg-3 bg-sheet bg-elev bg-sidebar bg-toolbar bg-menu card fg fg-2 fg-3 fg-ph sep accent link ok warn err m-get m-post m-put m-patch m-del m-other c-key c-str c-num c-kw c-dim`. Font keys = `THEME_FONT_KEYS` (`ui`, `mono`).

## Checks (`parse_theme`)
`parse_theme(bytes) -> (ThemeDef, Vec<Diagnostic>)`: hard errors above fail the file; anything wrong inside a variant is dropped with one warning each, so the token's default value shows instead.
- Unknown colour key → `color_theme.unknown_key {variant, key}`.
- Colour values: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb(r, g, b)`, `rgba(r, g, b, a)` with plain numbers (channels 0–255, alpha digits and `.`). Any value holding `var(`, `url(`, `;`, `{`, `}`, `\` or `expression(` is refused (`FORBIDDEN`), since the UI passes values to `style.setProperty`. Hex is stored lowercase, other forms trimmed. Bad → `color_theme.invalid_color {variant, key, value}`.
- Fonts: a list of 1–4 family names, each matching `^[\p{L}\p{N} _.-]{1,64}$`; else the whole list is dropped with `color_theme.invalid_font {variant, key}`.
- Contrast: pairs `fg/bg` and `fg/bg-sidebar` of each variant, only when both colours are set and opaque; WCAG 2.x ratio < 4.5 → `color_theme.low_contrast {variant, pair, ratio}` (one decimal). A warning, not a refusal.
- `normalized_json(def)`: pretty JSON of the `ThemeDef`, colours sorted by key, trailing `\n`. Every install and export writes this form, so the stored file is not the user's bytes.

## Store and catalog
- Per machine, not per workspace: `<settings dir>/themes/` (`THEMES_DIR`), where the settings dir is `SharedOptions::settings_dir()` (parent of `settings_path`). No `settings_path` (CLI, in-memory engines) → no store: the catalog has the built-ins only and `theme_install` fails with `color_theme.no_store`.
- The registry (`ThemeRegistry`) sits on `EngineShared`, so every engine of the process sees the same themes and the same theme in use.
- `Engine::themes()` → `ThemeCatalog { themes, active, warnings }`, read again from disk each call. Order: built-ins, then store files sorted by name (any case), then registered external themes in registration order. A store file that does not parse is left out with `color_theme.file_skipped {file}`.
- Ids: `builtin:<name>`, `file:<slug>` (file `<slug>.sendrook-theme.json`), `plugin:…`. `ThemeInfo { id, name, author, source, light, dark, swatch }`; `ThemeSource` is tagged by `type`: `builtin` / `file {file}` / `plugin {plugin_id}`. `swatch { side, main }` = `bg-sidebar` / `bg` of the light variant (dark for a dark-only theme); Sendrook Default has a fixed swatch.
- `theme_preview(path)`: parse + the name and id the install would get + `replaces` (id of the file theme with that name, any case); writes nothing. `theme_install(path, replace)`: a name taken by a built-in or file theme becomes `<name> (2)`, `(3)`… with a free slug; with `replace` the file theme of the same name is overwritten instead (a built-in never is).
- `theme_remove(id)`: built-in → `color_theme.builtin_readonly {id}`; unknown → `color_theme.not_found {id}`; the file goes through the shared `TrashBin` (deleted with `workspace.trash_unavailable` when there is none). When it was in use, `color_theme` is reset to `None` and `ThemeRemoved.settings` carries the new snapshot (revision +1).
- `theme_export(id, path)`: `normalized_json` of any theme, built-ins included.

## Built-in themes
`crates/engine/src/themes/builtin/*.sendrook-theme.json`, loaded with `include_str!` through `parse_theme`:
- `builtin:sendrook-default` (`BUILTIN_DEFAULT`): both variants empty, i.e. the app's own tokens. It is what `color_theme: None` means.
- `builtin:nord` (`BUILTIN_NORD`): dark only (so it forces dark mode). `bg #2e3440`, `bg-2` / `bg-sheet #363d4c`, `bg-sidebar #3b4252`, `fg #f2f4f8`, `accent #88c0d0`, plus the other keys. The accent-derived tokens (`--sel-fg`, `--focus`, `--fg-on-accent`) are not in the file; `applyAppearance` derives them. `contrast.test.ts` ("built-in Nord theme") runs the dark pairs over this file.

## Theme in use
- `UserSettings.color_theme: Option<String>` (theme id; `None` = Sendrook Default), saved with the other settings (`set_user_settings_checked`).
- `active_theme()` → `ActiveTheme { info, def, forced }`, cached per `color_theme` value; installs, removals and (un)registrations clear the cache. An id that names no theme (file deleted outside the app, `builtin:zzz`) resolves to Sendrook Default and `themes().warnings` gets `color_theme.missing {id}`; never an error.
- **Forced mode:** a theme with one variant forces it: `forced = Some(Dark)` for a dark-only theme, `Some(Light)` for a light-only one, `None` with both. `sendrook_model::effective_mode(settings.theme, def)` / `Engine::effective_mode()` gives the mode windows show: the forced one, else the `theme` setting.

## External themes (plugins)
`register_external_theme(id, source, bytes)`: `id` must start with `EXTERNAL_PREFIX` (`plugin:`, else `color_theme.not_found`); bytes go through `parse_theme` (errors refuse, warnings returned); registering an id again replaces it. `unregister_external_theme(id) -> bool`; a theme in use that goes away falls back to Sendrook Default with `color_theme.missing`. External themes are listed after file themes and can be chosen like any other; they are never written to the store.
- Plugins ([plugin.md](plugin.md)) put themes inline in their manifest (`provides.themes`, each ≤ 64 KiB, checked with `parse_theme` at install). Id `plugin:<plugin id>:<slugify(theme name)>`, source `ThemeSource::Plugin { plugin_id }` (`plugin_themes` in `plugins.rs`). They are registered through the synchronous helpers `ThemeRegistry::register_external_sync` / `unregister_external_sync` (the async `register_external_theme` uses the same helper), because `plugins::load` runs inside `EngineShared::new`.
- Registered while the plugin is enabled (startup load, approve, enable); dropped when it is disabled, becomes `new` (files changed on disk) or is removed. `PluginInfo.theme_ids` lists them even while unregistered. Removing the plugin whose theme is in use resets `color_theme` to `None` (`PluginRemoved.settings`); disabling it only unregisters, so `color_theme` stays and resolves to Sendrook Default with `color_theme.missing` until the plugin is enabled again.
- The app sends `themes://changed` after a plugin command whose themes changed, after `apply_shell` ([app.md](app.md#extensions-window)).

## App and UI
- Native chrome: every `native_theme(…)` / `apply_native_theme(…)` call in `app/src-tauri/src` (outside `appearance.rs`) passes `effective_mode()`, so a dark-only theme makes the title bar dark while the setting says Light ([app.md](app.md#system-appearance)).
- `AppInfo.color_theme` = `active_theme()` for the first paint; `themes://changed` (`ThemeCatalog`) reaches every window after `theme_install`, `theme_remove`, and a `settings_set` that changed `color_theme` (not on other settings changes).
- UI: `windowLook(root)` (`lib/styles/window-look.ts`) applies mode, then the theme's colours of that mode as inline `--<key>` on `<html>`, then fonts (`--theme-font`, `--theme-mono`), then `applyAppearance` with the theme accent ([ui.md](ui.md#colour-themes)).

## Want to change X → touch
| Want | Change |
|---|---|
| New theme colour key | token in `tokens.css` (`:root` and `[data-theme='dark']`) → `THEME_COLOR_KEYS` in `themes.rs` (test `theme_color_keys_exist_in_tokens_css` checks both blocks declare it) → pair in `contrast.test.ts` when it is text on a ground; add it to `SOFT_KEYS` in `window-look.ts` when increased contrast must keep the token value |
| New font slot | `ThemeFonts` (model) → `THEME_FONT_KEYS` + `variant` in `parse.rs` → a `--theme-<slot>` in `windowLook` and its `var(--theme-<slot>, …)` fallback in `tokens.css` |
| New built-in theme | JSON in `themes/builtin/` → `BUILTIN_*` id + entry in `builtins()` → Settings / gallery fixtures; a dark-only built-in also needs a contrast run like Nord |
| New theme warning / error | `Diagnostic` code `color_theme.*` (or `EngineError` variant + `code()` + `args()`) → `WARNING_CODES` / `ERROR_CODES` → `errors.ftl` en + vi ([i18n.md](i18n.md)) |
| Themes from a new source | `ThemeSource` variant → `register_external_theme` (or `register_external_sync` at startup) with its own id prefix rule |

## Traps
- `applyAppearance` writes `--accent`, `--focus`, `--sel-fg`… inline after the theme colours: a theme `accent` reaches the UI only as the accent passed to `applyAppearance` (`windowLook` skips `--accent` in the colour loop). Writing `--accent` directly would be overwritten.
- A theme value goes straight into `style.setProperty`: the refusal list (`FORBIDDEN`) is the only guard against `url(…)` fetches or declaration injection. Do not loosen it.
- A user theme is not checked by `contrast.test.ts`; only the `low_contrast` warning on `fg/bg` and `fg/bg-sidebar` tells the user.
- `color_theme` naming a missing theme is normal (file removed, plugin not loaded yet): keep it a warning; never reset the setting except in `theme_remove`.
- A builder or `apply_shell` path that passes `settings.theme` instead of `effective_mode()` leaves a light title bar under Nord.

## Verify
`cargo test -p sendrook-model --lib color_theme::`; `cargo test -p sendrook-engine --lib themes::` (parse, keys in `tokens.css`); `cargo test -p sendrook-engine --test runner themes_store::`; plugin themes `--test runner plugins_lifecycle::`; acceptance `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m11a::`; app `cargo test -p sendrook-app --test run_ipc extensions_ipc::`; UI `pnpm -C app/ui test src/lib/styles` (Nord contrast, `window-look`), `pnpm -C app/ui test:acceptance tests/acceptance/m11a`.
