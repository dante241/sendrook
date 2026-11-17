---
name: Sendrook
description: Local-first desktop API client that feels native on macOS, built on one token sheet.
colors:
  canvas: "oklch(0.995 0.002 250)"
  surface: "oklch(0.975 0.004 250)"
  surface-raised: "oklch(0.95 0.006 250)"
  ink: "oklch(0.24 0.012 250)"
  ink-muted: "oklch(0.47 0.014 250)"
  hairline: "oklch(0.9 0.007 250)"
  hairline-strong: "oklch(0.6 0.012 250)"
  accent: "oklch(0.53 0.15 256)"
  on-accent-light: "oklch(0.99 0 0)"
  on-accent-dark: "oklch(0.18 0.01 250)"
  danger: "oklch(0.54 0.19 27)"
  canvas-dark: "oklch(0.2 0.008 250)"
  surface-dark: "oklch(0.225 0.009 250)"
  surface-raised-dark: "oklch(0.27 0.01 250)"
  ink-dark: "oklch(0.93 0.006 250)"
  ink-muted-dark: "oklch(0.72 0.012 250)"
  hairline-dark: "oklch(0.33 0.012 250)"
  accent-dark: "oklch(0.72 0.13 256)"
  danger-dark: "oklch(0.7 0.16 27)"
typography:
  chrome:
    fontFamily: "-apple-system, BlinkMacSystemFont, \"SF Pro Text\", system-ui, \"Segoe UI\", \"Noto Sans\", \"Noto Sans CJK SC\", sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.45
  small:
    fontFamily: "-apple-system, BlinkMacSystemFont, \"SF Pro Text\", system-ui, \"Segoe UI\", \"Noto Sans\", \"Noto Sans CJK SC\", sans-serif"
    fontSize: "11px"
    fontWeight: 400
    lineHeight: 1.25
  title:
    fontFamily: "-apple-system, BlinkMacSystemFont, \"SF Pro Text\", system-ui, \"Segoe UI\", \"Noto Sans\", \"Noto Sans CJK SC\", sans-serif"
    fontSize: "15px"
    fontWeight: 600
    lineHeight: 1.25
  code:
    fontFamily: "ui-monospace, \"SF Mono\", \"Cascadia Code\", \"JetBrains Mono\", Menlo, Consolas, monospace"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.5
rounded:
  sm: "0.25rem"
  md: "0.375rem"
  lg: "0.625rem"
  round: "999px"
spacing:
  "1": "0.125rem"
  "2": "0.25rem"
  "3": "0.375rem"
  "4": "0.5rem"
  "5": "0.75rem"
  "6": "1rem"
  "7": "1.5rem"
  "8": "2rem"
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.on-accent-light}"
    rounded: "{rounded.md}"
  button-default:
    backgroundColor: "{colors.canvas}"
    textColor: "{colors.ink}"
    rounded: "{rounded.md}"
  button-icon:
    textColor: "{colors.ink-muted}"
    rounded: "{rounded.md}"
    size: "1.75rem"
  modal:
    backgroundColor: "{colors.canvas}"
    textColor: "{colors.ink}"
    rounded: "{rounded.lg}"
  toast:
    backgroundColor: "{colors.canvas}"
    textColor: "{colors.ink}"
    rounded: "{rounded.md}"
---

# Design System: Sendrook

The single source of values is `app/ui/src/lib/styles/tokens.css`; app-wide rules live in `app/ui/src/lib/styles/base.css`. Both are imported once in `app/ui/src/main.ts` before the app mounts. The frontmatter above mirrors the light and dark core of the sheet; when they disagree, `tokens.css` wins. Component code references tokens only (`var(--…)`); the guard `app/ui/src/lib/styles/no-hardcoded-style.test.ts` fails on any literal colour, size, font, radius, shadow, duration or `cursor: pointer` outside the token sheet.

## 1. Overview

**Creative North Star: "Shipped with the OS"**

Sendrook should look like a utility Apple or the desktop vendor could have shipped: a neutral, cool blue-grey workspace, the system font at 13px, the system accent on actions and selection, a translucent sidebar over the desktop on macOS, and nothing else asking for attention. Density is high and steady, like Finder list view or Xcode's navigator; the request and the response are the content and the chrome recedes.

The system rejects web-app tells: custom HTML context menus, hand cursors on chrome, selectable button labels, branded colour on idle controls, ghost cards, side-stripe borders, glassmorphism outside the native sidebar material, and motion for its own sake.

**Key Characteristics:**
- One cool neutral ramp (OKLCH hue 250) plus a single accent; light on `:root`, dark on `[data-theme='dark']`.
- System font stack at a fixed 13px chrome size; the editor font and size come from user settings.
- Flat surfaces separated by tone and hairlines; shadows only on floating layers (popovers, toasts, modals).
- Motion at 150 to 200 ms, colour and opacity only, zero under Reduce Motion.
- macOS: Overlay title bar with traffic lights inside the content, sidebar vibrancy, system accent and focus ring, native context menus.

## 2. Colors: The Cool Neutral Palette

Restrained: tinted neutrals carry the whole interface; the accent and the information colours (method, status, syntax) are the only hues. Every colour value is `oklch(...)` or `transparent`.

### Primary
- **System Accent** (`--color-accent`, light `oklch(0.53 0.15 256)`, dark `oklch(0.72 0.13 256)`): primary buttons, links, current selection, focus and state indicators only. On macOS the UI overrides it at runtime with the user's system accent colour (inline style on `<html>`), so never assume it is blue.
- **On Accent** (`--color-accent-text`): text on the accent. Resolves to `--color-on-accent-light` (`oklch(0.99 0 0)`) or `--color-on-accent-dark` (`oklch(0.18 0.01 250)`); the runtime picks whichever contrasts more with the live accent.
- **Focus Ring** (`--color-focus-ring`): defaults to the accent; on macOS replaced by the system keyboard focus indicator colour.
- **Selection** (`--color-selection`): accent at 18% (light) / 25% (dark) alpha for selected rows and text.

### Neutral
- **Canvas** (`--color-bg`, light `oklch(0.995 0.002 250)`, dark `oklch(0.2 0.008 250)`): window background on Windows/Linux, modal and toast fill.
- **App Background** (`--color-app-bg`): the canvas, or `transparent` under `.platform-macos` so the window material shows through.
- **Surface** (`--color-surface`, light `oklch(0.975 0.004 250)`, dark `oklch(0.225 0.009 250)`): editor, viewer and tab panes. Always opaque.
- **Surface Raised** (`--color-surface-2`, light `oklch(0.95 0.006 250)`, dark `oklch(0.27 0.01 250)`): hover fills, inset blocks such as toast details.
- **Sidebar** (`--color-sidebar`): the surface, or `transparent` under `.platform-macos` (vibrancy); solid again under `prefers-contrast: more`.
- **Ink** (`--color-text`, light `oklch(0.24 0.012 250)`, dark `oklch(0.93 0.006 250)`) and **Ink Muted** (`--color-text-muted`, light `oklch(0.47 0.014 250)`, dark `oklch(0.72 0.012 250)`): body and secondary text.
- **Hairline** (`--color-border`) and **Hairline Strong** (`--color-border-strong`): dividers, and control borders that must reach 3:1.
- **Backdrop** (`--color-backdrop`): modal scrim.

### Information colours
- **Danger** (`--color-danger`): errors, destructive actions, 5xx.
- **Methods** (`--color-method-get|post|put|patch|delete|head|options|other`): method labels in the sidebar and URL bar. `other` falls back to muted ink.
- **Status** (`--color-status-2xx|3xx|4xx|5xx`): response status badge.
- **Syntax** (`--color-syntax-key|string|number|boolean|null|keyword|comment|punctuation|tag|attribute|invalid`): the CodeMirror highlight style and the viewer's JSON tree.
- **Search** (`--color-search`, `--color-search-current`): find-in-body matches.
- **Preview Canvas** (`--color-preview-canvas`): the backdrop behind image/PDF/HTML previews.

### Named Rules
**The One Accent Rule.** The accent appears only on actions, selection and state. Idle controls, headings and decoration are neutral.

**The Opaque Panes Rule.** Only the sidebar and app background may be translucent, and only on macOS. Editor, viewer and tab panes stay opaque so text contrast never depends on the wallpaper.

**The Measured Contrast Rule.** Text pairs reach 4.5:1 and control borders / focus ring / large text reach 3:1 in light, dark and increased contrast. `app/ui/src/lib/styles/contrast.test.ts` computes it from the token sheet; change a colour, run the test.

## 3. Typography

**Body Font:** `--font-ui`: `-apple-system, BlinkMacSystemFont, "SF Pro Text", system-ui, "Segoe UI", "Noto Sans", "Noto Sans CJK SC", sans-serif`
**Mono Font:** `--font-mono`: `ui-monospace, "SF Mono", "Cascadia Code", "JetBrains Mono", Menlo, Consolas, monospace`

**Character:** One system sans for everything in the chrome, one system mono for request and response data. The fallbacks cover Windows, Linux, Vietnamese diacritics and CJK.

### Hierarchy
- **Title** (`--font-weight-semibold` 600, `--font-size-large` 15px, `--line-height-tight` 1.25): dialog and section headings.
- **Chrome** (`--font-weight-regular` 400, `--font-size-chrome` 13px, `--line-height-normal` 1.45): every label, button, row and tab. Set on `body` in base.css.
- **Emphasis** (`--font-weight-medium` 500): form field labels and legends in Settings; `--font-weight-semibold` marks headings inside the sidebar.
- **Small** (`--font-size-small` 11px): error codes, hints, counts.
- **Code** (`--editor-font`, `--editor-font-size`, `--line-height-code` 1.5): editor and viewer. These two runtime variables are written on `<html>` from user settings and default to `--font-mono`.

### Named Rules
**The Fixed Chrome Rule.** Chrome text is 13px and does not scale with content; UI zoom scales the rem-based layout (`html { font-size: calc(var(--ui-zoom) * 100%) }`), while the editor keeps its own size.

## 4. Elevation

Flat by default. Panes are separated by tone (`--color-bg`, `--color-surface`, `--color-surface-2`) and 1px hairlines (`--border-width` with `--color-border`). Shadows exist only for layers that float above the window content. Stacking uses `--z-dropdown` (20), `--z-modal` (30), `--z-toast` (40).

### Shadow Vocabulary
- **Popover** (`--shadow-popover`): toasts and dropdowns.
- **Modal** (`--shadow-modal`): dialogs (settings, confirm, conflict, cheat sheet).

Dark theme redefines both with black at higher alpha.

### Named Rules
**The No Ghost Card Rule.** A container never combines a hairline border with a wide soft shadow as decoration. Floating layers take a shadow token; in-flow containers take tone or a hairline, never both for show.

## 5. Components

Spacing uses the rem scale `--space-1` (0.125rem) to `--space-8` (2rem). Radii: `--radius-sm` (0.25rem) for inset blocks and pills, `--radius-md` (0.375rem) for controls and toasts, `--radius-lg` (0.625rem) for dialogs, `--radius-round` for count badges and dots. Fixed geometry tokens mirror the JS constants used for virtual scrolling: `--size-row-tree` (28px, sidebar rows), `--size-row-line` (20px, viewer lines), `--size-control` (1.75rem), `--indent-step` (0.875rem), `--sidebar-width-default` (260px), `--titlebar-height` (2.5rem), `--traffic-light-inset` (5rem). Pane geometry: `--size-pane-header` (2.75rem, the first row of every pane) and `--size-field` (2rem, the URL field and the Send button).

### Shared components
One kind of control looks and behaves the same on every screen. Each primitive below exists once; a surface uses it and adds placement only (margin, flex, grid position), never its own colour, height, padding or border for it. The global classes live in `app/ui/src/lib/styles/base.css` under `:where()`, so placement rules in a component always win without fighting specificity.

- **Pane header (`.pane-header`):** the first row of a pane, `--size-pane-header` tall, centred, `--space-4` gap, `--space-5` inline padding. The request URL bar and the response status line are both pane headers, so the two panes line up. A new pane starts with one.
- **Toolbar (`.toolbar`, `.spacer` child):** a row of tools above or below content, `--size-control` tall, `--space-3` gap. One toolbar per content area: the response body has exactly one above it and the JSONPath/jq filter in the bar below.
- **Pill (`.pill`):** a fact chip such as status, time or size. `--color-surface-2` fill, muted text, tabular numbers. A status colour is the only thing a surface may add (`.pill[data-class='2xx']`).
- **Data table (`table.data-table`, wrapper `.data-table-scroll`):** every read-only table of keys and values (response headers and cookies, Sent, request settings, console). One row height, hairline rows, muted column headers that never break mid-word, monospace values that wrap anywhere; wide tables scroll sideways inside the wrapper.
- **Segmented (`common/Segmented.svelte`):** the only mode switch (Pretty/Raw/Hex, Edit/Preview, Table/Bulk). A labelled `role="group"` of buttons with exactly one `aria-pressed`. One Tab stop (the pressed option); Left/Right (and Up/Down) pick the previous/next option with wrap, Home/End the first/last, and focus follows. A lone on/off toggle (wrap, regex, record a shortcut) is a single `aria-pressed` button, not a group.
- **EmptyState (`common/EmptyState.svelte`):** the only empty, waiting or failed message. Centred, muted (or `tone="error"`), with an optional action. Surfaces never style their own `.note` or `.empty`.
- **CountBadge (`common/CountBadge.svelte`):** the count after a tab label (request sub-tabs, response sections); nothing at 0.

**The One Primitive Rule.** If a surface needs something that looks like one of these, it uses the primitive. If the primitive cannot do it, change the primitive for everyone. `app/ui/src/lib/styles/ui-consistency.test.ts` fails on a local `.note`/`.empty` style, a hand-made `aria-pressed` group, a `<table>` without `data-table` and any `button.link`.

### Buttons
- **Shape:** `--radius-md`, chrome font, arrow cursor (never `pointer`).
- **Default:** canvas fill, hairline border, ink text; hover fills `--color-surface-2`; disabled at reduced opacity.
- **Primary (`.primary`):** accent fill and border, `--color-accent-text` label. One per view (Send in the URL bar; Cancel while sending drops back to the default style).
- **Subtle (`.subtle`):** transparent, muted label, hover fills `--color-surface-2`. Every secondary action in content (Format, Override, Save as example, Clear, Record) uses it; there is no link-coloured button.
- **Icon (`.icon`):** `--size-control` square, transparent until hover.
- **Focus:** the global `:focus-visible` ring (2 x `--border-width` in `--color-focus-ring`, offset 1 border width). Components never remove it without a token-based replacement.

### Cards / Containers
- **Modal:** canvas fill, `--radius-lg`, `--shadow-modal`, backdrop `--color-backdrop`; fades in at `--duration-fast` and rises at `--duration-normal`.
- **Toast:** canvas fill, hairline border, `--radius-md`, `--shadow-popover`, stacked bottom-right at `--z-toast`. Expanded details sit in a `--color-surface-2` inset block and are selectable.

### Inputs / Fields
- **Style:** inherit font and colour; text cursor and text selection enabled (base.css).
- **Focus:** global focus ring. The CodeMirror body editor uses the same ring on `.cm-focused` and colours tokens through `--color-syntax-*`.

### Navigation
- **Title bar (macOS):** a drag region `--titlebar-height` tall that leaves `--traffic-light-inset` for the traffic lights; no interactive control sits inside it. Windows and Linux keep the system title bar.
- **Sidebar:** request tree on `--color-sidebar` (vibrancy on macOS), rows `--size-row-tree` high, method label coloured by `--color-method-*`.
- **Tabs and panes:** opaque `--color-surface`; the active tab lifts to the canvas tone with ink text and a thin accent underline (selection state, the accent's job).
- **Context menus:** always the native OS menu through `app/ui/src/lib/native-menu.ts`; sidebar rows, tabs, key-value rows and the response body each have one.

### Response Viewer
Not CodeMirror: `BodyView` renders a virtualised line list, a JSON tree, previews and hex. JSON tree spans carry `data-syntax` (`key`, `string`, `number`, `boolean`, `null`) coloured by the matching `--color-syntax-*`; the body, response headers/cookies and Sent values are `data-selectable`.

## 6. Do's and Don'ts

### Do:
- **Do** take every colour, size, font, radius, shadow and duration from `tokens.css` through `var(--…)`. Missing a value? Add a token there first.
- **Do** keep chrome unselectable with the arrow cursor, and mark copyable data with `data-selectable` (selection plus text cursor come from base.css).
- **Do** use `--duration-fast` (150ms) or `--duration-normal` (200ms) with `--ease-out`, on colour, opacity or small transforms only. Reduce Motion zeroes both.
- **Do** open context menus through `openContextMenu(event, items)` with Fluent-translated labels.
- **Do** keep the editor, viewer and tab panes on opaque `--color-surface`.
- **Do** run `contrast.test.ts` after touching any colour token.

### Don't:
- **Don't** build HTML context menus, hand-drawn title bars or custom scrollbars: anything that betrays a web view.
- **Don't** use `cursor: pointer` anywhere; splitters keep `col-resize`/`row-resize` and drag handles keep `grab`.
- **Don't** ship ghost cards (hairline border plus wide soft shadow) or coloured side-stripe borders.
- **Don't** add glassmorphism or translucency outside the macOS sidebar material.
- **Don't** put the accent on idle controls or decoration, or use full-saturation colour on inactive states.
- **Don't** add decorative motion, page-load choreography or any duration above 200ms.
- **Don't** write em dashes in UI copy, or any visible text outside the `.ftl` files.
