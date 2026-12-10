---
description: "UI contrast, selected-state marks and 1024-1600 px layout; auto-loads when editing app/ui/**"
scope: "tool:edit(app/ui/**), tool:write(app/ui/**)"
condition: ".*"
---
# UI: contrast, selection marks, responsive layout

Auto-loads when editing `app/ui/**`; also the review checklist for every diff under `app/ui/**` and `tools/fidelity/**`.
Tokens and kit components only (token / ownership guards in `app/ui/src/lib/styles`). Module map and traps: `docs/knowledge/modules/ui.md`.

## Contrast
- Text MUST reach ≥ 4.5:1 against its background, light and dark, through tokens. Never a raw colour, never `opacity` to dim text.
- A selected/active indicator (section tab, response tab, request tab, segmented button, selected row) MUST reach ≥ 3:1 against the adjacent background via `--sel-mark` (bar, underline or inset ring). A faint fill alone is NOT a selection indicator, even when the mockup uses one.
- An input nested in a selected or coloured row (rename field, inline edit) MUST set its own `background` and `color` explicitly; never inherit the row's selected text colour.
- Check: `pnpm -C app/ui test src/lib/styles` (contrast tests); add the new pair there when you introduce a new text/background or mark/background combination.

## Layout 1024-1600 px
- Every screen MUST hold at window widths 1024, 1285 and 1600 px:
  - no text clipped mid-word: overflow ends in `…` (ellipsis) or moves into an overflow ("More") menu;
  - no overlapping interactive controls;
  - no unintended horizontal scrollbar.
- Size with flex/min/max and tokens; never fixed widths that only fit the mockup frame.

## New screens
- Every new screen or sheet MUST get a dev fixture and an entry in the responsive gate `tools/fidelity/responsive.js` (`node tools/fidelity/responsive.js`), plus a fidelity pair in `tools/fidelity/screens.json` when a mockup artboard exists (`tools/fidelity/README.md`).
- Any departure from the mockup (colour, size, behaviour) MUST be recorded as a decision in the phase context before it ships. Never silently "fix" or copy the mockup.

## Anti-pattern
```css
/* selected = slightly darker pill: about 1.2:1, invisible */
.tab[aria-selected='true'] { background: var(--fill-2); }
/* rename input inherits the selected row's white text on a white field */
.row.selected input { background: var(--bg); }
```
Fix: add a `--sel-mark` bar/ring to the selected state; give the input `background` and `color` tokens explicitly.
