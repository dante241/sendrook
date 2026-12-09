---
name: Sendrook
description: Local-first desktop API client that feels native on macOS, built on one token sheet and one component kit.
colors:
  bg: "#ffffff"
  bg-2: "#f5f5f7"
  bg-3: "#efeff2"
  bg-sheet: "#f4f4f6"
  bg-toolbar: "#f7f7f8"
  fg: "#1d1d1f"
  fg-2: "#5f5f66"
  fg-3: "#6a6a6f"
  fg-ph: "#626268"
  accent: "#0a64d6"
  link: "#0a64d6"
  focus: "#0a64d6"
  ok: "#1e7b38"
  warn: "#94540a"
  err: "#c4271a"
  field-border: "rgba(0, 0, 0, 0.44)"
  bg-dark: "#1e1e20"
  bg-2-dark: "#2a2a2d"
  bg-3-dark: "#333336"
  bg-sheet-dark: "#2c2c2e"
  bg-elev-dark: "#39393b"
  fg-dark: "#f2f2f7"
  fg-2-dark: "#ababb2"
  fg-3-dark: "#a4a4aa"
  fg-ph-dark: "#a4a4aa"
  accent-dark: "#2472e0"
  link-dark: "#7aacff"
  focus-dark: "#3c8cff"
  ok-dark: "#4cc46a"
  warn-dark: "#f0ae45"
  err-dark: "#ff7f75"
  field-border-dark: "rgba(255, 255, 255, 0.38)"
typography:
  chrome:
    fontFamily: "-apple-system, BlinkMacSystemFont, \"SF Pro Text\", system-ui, \"Segoe UI\", \"Noto Sans\", \"Noto Sans CJK SC\", sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.45
  mono:
    fontFamily: "ui-monospace, \"SF Mono\", \"Cascadia Code\", \"JetBrains Mono\", Menlo, Consolas, monospace"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.5
  small:
    fontSize: "11px"
  title:
    fontSize: "15px"
    fontWeight: 600
    lineHeight: 1.25
rounded:
  xs: "0.25rem"
  sm: "0.375rem"
  md: "0.5rem"
  lg: "0.625rem"
  xl: "0.75rem"
  card: "0.75rem"
  pill: "999px"
spacing:
  s05: "0.125rem"
  s1: "0.25rem"
  s15: "0.375rem"
  s2: "0.5rem"
  s3: "0.75rem"
  s4: "1rem"
  s5: "1.25rem"
  s6: "1.5rem"
  s8: "2rem"
---

# Design System: Sendrook

Values live in one sheet, `app/ui/src/lib/styles/tokens.css` (names of the macOS design pack); the design classes live in `app/ui/src/lib/styles/components.css`; app-wide rules (focus, selection, cursor, motion) live in `app/ui/src/lib/styles/base.css`. The frontmatter mirrors the core of the sheet; when they disagree, `tokens.css` wins. Light theme on `:root`, dark on `:root[data-theme='dark']`, then the macOS material (`.platform-macos`), `prefers-contrast: more` and `prefers-reduced-motion`.

## 1. Overview

**Creative North Star: "Shipped with the OS"**

Sendrook should look like a utility Apple could have shipped on macOS Tahoe: neutral grey surfaces, the system font at 13px, the system accent on actions and selection, a floating sidebar over the native material, toolbar controls in glass capsules, and nothing else asking for attention. Density is high and steady, like Finder list view or Xcode's navigator; the request and the response are the content and the chrome recedes.

The system rejects web-app tells: custom HTML context menus, hand cursors on chrome, selectable button labels, branded colour on idle controls, ghost cards, side-stripe borders and motion for its own sake.

**Key Characteristics:**
- Neutral surfaces (`--bg`, `--bg-2`, `--bg-3`, `--bg-sheet`, `--bg-toolbar`) plus one accent; information colours only for methods, status and syntax.
- System font at a fixed 13px chrome size (`--fs-chrome`), 12px mono (`--fs-mono`); the editor font and size come from user settings.
- Flat panes separated by tone and hairlines; shadows and glass only on layers and capsules that float.
- Motion at 150 (`--fast`) or 200 ms (`--normal`), colour, opacity and small transforms only, zero under Reduce Motion.
- macOS: overlay title bar with the traffic lights inside the content, native sidebar material, system accent and focus colour, native context menus.

## 2. Colors

### Accent
- **Accent** (`--accent`, light `#0A64D6`, dark `#2472E0`): default buttons, the current selection, state. On macOS the system accent overrides it inline on `<html>` (with `--accent-tint`, `--fg-on-accent` and `--focus`); `--accent-hover`, `--accent-press`, `--accent-soft`, `--accent-tint` mix it, so they follow.
- **Link** (`--link`, light `#0A64D6`, dark `#7AACFF`): accent-coloured text (`.link`, `.btn.plain`, `.tag.accent`, `.ws-check`). It keeps the theme value whatever accent the user picks, so link text keeps its contrast.
- **Focus** (`--focus`, light `#0A64D6`, dark `#3C8CFF`): opaque, at least 3:1 on every surface.
- **On accent** (`--fg-on-accent`): text and marks on an accent fill (a highlighted menu row, the default button).

### Surfaces
- **Window** (`--bg`, light `#FFFFFF`, dark `#1E1E20`): editor and viewer panes, always opaque. `--bg-app` is the window behind everything: `--bg`, or `transparent` on macOS for the native material.
- **Raised** (`--bg-2` `#F5F5F7` / `#2A2A2D`, `--bg-3` `#EFEFF2` / `#333336`), **Sheet** (`--bg-sheet` `#F4F4F6` / `#2C2C2E`), **Toolbar** (`--bg-toolbar`), **Elevated** (`--bg-elev`, dark `#39393B`): grouped content, sheets, toolbars, dark popovers.
- **Sidebar** (`--bg-sidebar`): `--bg-2`; on macOS a translucent tint over the native material (`rgba(234,234,239,.74)` / `rgba(38,38,42,.72)`); solid `--bg-2` again under Increase Contrast.
- **Menu** (`--bg-menu`), **Glass** (`--glass`, `--glass-edge`, `--glass-hi`), **Card** (`--card`), **Toast** (`--toast`), **Dim** (`--dim`, the window behind a sheet).

### Text
- `--fg` (`#1D1D1F` / `#F2F2F7`) body, `--fg-2` (`#5F5F66` / `#ABABB2`) secondary, `--fg-3` (`#6A6A6F` / `#A4A4AA`) tertiary, `--fg-ph` (`#626268` / `#A4A4AA`) placeholders. `--fg-3` and `--fg-ph` are darkened (light) and lightened (dark) from the design pack so every pair reaches 4.5:1.

### Lines, fills, controls
- Separators `--sep`, `--sep-strong`, `--sep-soft`; fills `--fill-1..3`.
- Buttons `--ctl-bg`, `--ctl-border`, `--ctl-shadow`; fields `--field-bg`, `--field-border` (light `rgba(0,0,0,.44)`, dark `rgba(255,255,255,.38)`), `--field-inset`; checkboxes `--check-bg`, `--check-border` (same values as the field border: an input is recognised by its border alone); switch knob `--knob`.

### Information colours
- **Status:** `--ok` (`#1E7B38` / `#4CC46A`), `--warn` (`#94540A` / `#F0AE45`), `--err` (`#C4271A` / `#FF7F75`), each with a `-soft` fill.
- **Methods:** `--m-get|post|put|patch|del|gql|stream|other` (`--m-head`, `--m-options` alias them); `--st-3xx` for redirects.
- **Code:** `--c-key|str|num|kw|dim` and their aliases (`--c-bool`, `--c-null`, `--c-punct`, `--c-comment`, `--c-tag`, `--c-attr`, `--c-invalid`); find matches `--find`, `--find-current`; diff lines `--diff-ins`, `--diff-del`.
- **Template variables:** `--var-fg` (`#0858BE` / `#8CB8FF`), `--var-bg`, `--var-bad-*`, `--var-dyn-fg`, `--var-leak-fg`; origin badge `--badge-fg`, `--badge-bg`.
- **Environments and tiles:** `--env-green|amber|red|gray`, `--tile-blue|gray|green|orange|purple|red|teal`.

### Named Rules
**The One Accent Rule.** The accent appears only on actions, selection and state. Idle controls, headings and decoration are neutral; accent-coloured text uses `--link`.

**The Solid Panes Rule.** The editor and viewer panes stay opaque, so text contrast never depends on the wallpaper. Translucency is limited to the native sidebar material and the simulated glass the design draws: toolbar button groups, the selected request tab, the palette, the status message and error cards, popover menus (`backdrop-filter` with `--glass`).

**The Measured Contrast Rule.** `app/ui/src/lib/styles/contrast.test.ts` computes WCAG 2.x ratios from the sheet in light, dark and Increase Contrast. Text (`--fg`, `--fg-2`, `--fg-3`, `--fg-ph`, `--link`, status, method, code and variable colours) reaches 4.5:1 on `--bg`, `--bg-2`, `--bg-3`, `--bg-sheet`, `--bg-toolbar`, the sidebar over `--bg`, the toast over `--bg` and, in dark, `--bg-elev`; `--fg-ph` also on the sidebar search fill and `--field-bg`. `--field-border`, `--check-border` and `--focus` reach 3:1. Exempt from 3:1 (closed list): `--ctl-border` (a labelled button needs no border contrast), `--sep`, `--sep-strong`, `--sep-soft` (decorative); under Increase Contrast `--sep` still reaches 3:1. Change a colour, run the test.

## 3. Typography

**Chrome:** `--font`: `-apple-system, BlinkMacSystemFont, "SF Pro Text", system-ui, "Segoe UI", "Noto Sans", "Noto Sans CJK SC", sans-serif`
**Mono:** `--mono`: `ui-monospace, "SF Mono", "Cascadia Code", "JetBrains Mono", Menlo, Consolas, monospace`

One system sans for the chrome, one system mono for request and response data; the fallbacks cover Windows, Linux, Vietnamese diacritics and CJK.

- **Title** (`--fs-title` 15px, `--fw-semibold`, `--lh-tight`): sheet and window headings.
- **Chrome** (`--fs-chrome` 13px, `--fw-regular`, `--lh-normal`): labels, buttons, rows. Set on `body`.
- **Mono and dense chrome** (`--fs-mono` 12px): tabs, compact buttons, code. **Small** (`--fs-small` 11px): hints, counts, codes.
- **Code** (`--editor-font`, `--editor-font-size`, `--lh-code`): editor and viewer, written on `<html>` from user settings.

**The Fixed Chrome Rule.** Chrome text sizes are px and do not follow the UI zoom; spacing, radii and heights are rem, so the layout scales.

## 4. Elevation and glass

Panes are separated by tone and hairlines (`--hairline`: 1px, 0.5px on macOS). Shadows: `--sh-1` (capsules), `--sh-pop` (popovers, menus, toasts), `--sh-modal` (sheets, alerts), `--sh-glass` (glass capsules). Layers: `--z-menu` (30), `--z-sheet` (40), `--z-toast` (50).

**The No Ghost Card Rule.** A container never combines a hairline border with a wide soft shadow for decoration. Floating layers take a shadow token; in-flow cards (`.box`) take the `--card` tone and inset separators, no shadow.

## 5. Components

Spacing `--s05` (0.125rem) to `--s8` (2rem); radii `--r-xs` to `--r-xl`, `--r-inset` (fields), `--r-card`, `--r-row`, `--r-side`, `--r-pill`; heights `--h-sm` (1.25rem), `--h-md` (1.5rem), `--h-lg` (1.75rem), `--h-field` (2rem), `--h-xl`, `--h-titlebar` (2.5rem), `--h-pane` (2.75rem), `--h-console`; geometry `--w-sidebar`, `--w-traffic`, `--inset-side`, `--indent`, and the px row heights of the virtual lists `--row-tree` (30px) and `--row-line` (19px).

### The kit
The design classes (`.btn`, `.pop`, `.fld`, `.input`, `.search`, `.seg`, `.utabs`, `.tabsbar`, `.tabs`, `.tab`, `.tbl`, `.box`, `.frow`, `.sheet`, `.alert`, `.menu`, `.mi`, `.toast`, `.empty`, `.side-empty`, `.meth`, `.st`, `.rstat`, `.tag`, `.kbd`, `.tile`, `.link`) are defined only in `components.css` and the kit, `app/ui/src/lib/ui/*.svelte`. A screen renders the kit component and adds placement only (a wrapper's flex, grid or margin); when it needs another look, the kit gets a prop for everyone:

- **Controls:** `Button` (`variant` normal, default, danger, plain, link, icon; `size` sm, md, lg; the only way to a `.link`), `ToolbarButton`, `PopUp` (`plain`, `size`), `TextField` (`mono`, `size`, `invalid`, `help`), `SearchField` (`count`, `mono`, `size`), `Check`, `Radio`, `Switch`, `Segmented` (`variant` default or nav, `size`; the only toggle group), `SectionTabs` (one level of tabs with counts and dots; `scroll` for one sideways-scrolling row), `Kbd`, `Tag`, `MethodBadge`, `StatusPill`, `CountBadge`, `IconTile`, `Icon`.
- **Containers:** `Card` (`.box`), `FormRow` (label and hint left, control right; `grow` gives the control the rest of the row), `Table` (`.tbl` with `data-table`), `Toolbar`, `Menu`, `VirtualList`, `Empty` (the only empty, waiting or failed message).
- **Layers:** `Sheet` (drops from under the toolbar over `--dim`, modal: focus trap, inert background, focus return), `Alert`, `WarningsSheet`, `StatusMessage` (one polite status line in the status bar, with Undo and the warnings button), `ErrorCard` (at most three, `role="alert"`).

**Focus.** Every focus state is the ring `box-shadow: 0 0 0 3px var(--focus)` (`:focus-visible`), never a removed outline without it.

**Icons.** Lucide through `Icon` only (`@lucide/svelte`, pinned): stroke 1.75 from 15px, 2.3 below 13px; heavier in tiles and check marks.

**Guards.** `no-hardcoded-style.test.ts` fails on a literal colour, length, radius, shadow or duration and on `cursor: pointer` in any component, `components.css` or CodeMirror theme; hairlines go through `var(--hairline)`. `ui-consistency.test.ts` fails on a design class styled outside the kit, a `.note`/`.empty-state` style, a hand-made `aria-pressed` group, a `<table>` without `data-table` and a `.link` outside `Button`. `no-inline-svg.test.ts` fails on a hand-written `<svg>` in a screen or window; `legacy-imports.test.ts` on an import of a removed module.

### Navigation
- **Title bar (macOS):** a drag region `--h-titlebar` tall leaving `--w-traffic` for the traffic lights; no control sits inside it. Windows and Linux keep the system title bar.
- **Sidebar:** floats inside the window with `--r-side` corners over `--bg-sidebar`; rows `--row-tree` high with an accent-filled current row; the workspace switcher and filter sit in its head.
- **Toolbar:** no bar; items sit in glass capsules.
- **Request tabs:** capsules on a clear strip; the selected one is glass. Section tabs (`.utabs`) are a tinted capsule, labels cut with an ellipsis and a `title`.
- **Status bar:** transparent footer with the environment pop-up, the proxy, the status message and the stack and console toggles.
- **Context menus:** always the native OS menu (`openContextMenu`).

## 6. Do's and Don'ts

### Do:
- **Do** take every value from `tokens.css` through `var(--…)`; missing one, add a token first.
- **Do** build screens from the kit and give it a prop when a screen needs a variant.
- **Do** keep chrome unselectable with the arrow cursor and mark copyable data `data-selectable`.
- **Do** keep motion at `--fast` or `--normal` with `--ease`, on colour, opacity or small transforms.
- **Do** run `contrast.test.ts` after touching any colour token.

### Don't:
- **Don't** style a design class in a component's `<style>`, or draw an icon with an inline `<svg>`.
- **Don't** build HTML context menus, hand-drawn title bars or custom scrollbars.
- **Don't** use `cursor: pointer`; splitters keep `col-resize`/`row-resize`, drag handles `grab`.
- **Don't** ship ghost cards or coloured side-stripe borders, or glass on the editor and viewer panes.
- **Don't** give buttons or tabs a fixed width for their label (`min-*`/`max-*` only); a cut label gets a `title`.
- **Don't** put the accent on idle controls or decoration.
- **Don't** add decorative motion or any duration above 200 ms.
- **Don't** write em dashes in copy, or visible text outside the `.ftl` files.
