# Product

## Register

product

## Users

Backend developers and QA engineers who send HTTP requests all day while building and testing APIs. They work on macOS, Windows or Linux, usually next to an editor, a terminal and git. A request collection is a folder of YAML files in their repository, reviewed in diffs like any other code. The job on every screen is the same: compose a request, send it, read the response, keep the collection tidy. Users switch between English and Vietnamese UI; Vietnamese strings run about 30% longer.

## Product Purpose

Sendrook is a local-first desktop API client (the Postman / Insomnia job) with a Rust engine shared by the GUI and the `sendrook` CLI. It opens fast, stays light on memory, needs no account or cloud sync, and stores one request per text file so collections diff and merge cleanly. Success: a developer drops Postman for daily work and runs the same collection in CI.

## Brand Personality

Quiet, precise, native. The app should feel like it shipped with the operating system: on macOS it sits next to Finder and Notes without looking out of place (system font, system accent, vibrant sidebar, native menus). Voice in copy is plain and direct, names things by what they do, and never uses em dashes. The emotional goal is trust: the tool disappears and the request and response are the only things that matter.

## Anti-references

- Electron-style API clients with branded chrome, marketing colours on every control and a web page feel inside a window.
- Custom HTML context menus, hand-drawn title bars, pointer (hand) cursors on chrome, selectable button labels: anything that betrays a web view.
- Ghost cards (hairline border plus a wide soft shadow), coloured side-stripe borders, glassmorphism beyond the native sidebar material and the simulated glass the design draws (toolbar button groups, the selected request tab, the palette, the status message and error cards, popover menus); editor and viewer panes stay solid.
- Decorative motion, page-load choreography, transitions longer than 200 ms.
- Full-saturation accents on inactive states; colour used as decoration instead of meaning.

## Design Principles

1. **Native first.** Use the platform's own affordances (title bar, sidebar material, context menus, focus ring, accent colour, cursor and selection behaviour) before inventing one.
2. **The task is the interface.** Requests and responses own the space; chrome stays neutral and dense so data reads first.
3. **One vocabulary everywhere.** Every screen draws from one token set; the same control looks and behaves the same in sidebar, editor, viewer and settings.
4. **Colour means something.** The accent marks actions, selection and state; method, status and syntax colours carry information; nothing else is coloured.
5. **Calm under change.** Theme switches, startup and state changes never flash or animate for show.

## Accessibility & Inclusion

- WCAG 2.x AA contrast: body text at least 4.5:1, large text, control borders and the focus ring at least 3:1, in light, dark and increased-contrast modes (checked by a contrast test against the token sheet).
- Reduce Motion sets every duration to zero; Increase Contrast darkens muted text and borders and makes the sidebar opaque.
- Every focusable element shows the focus ring; keyboard shortcuts cover the main flows and are listed in the cheat sheet.
- Layout tolerates longer Vietnamese strings and uses logical properties; the default font stack covers Vietnamese diacritics and CJK.
- Method and status are never conveyed by colour alone; the text label is always present.
