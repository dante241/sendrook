# M7A T19 — fidelity decisions (BA, 2026-12-14)

Input: `evidence/fidelity/REPORT.md` (hash `afe95b614978bc63`, 32/52 PASS), captures `evidence/fidelity/app/*`, heatmaps `diff/*`, refs `tools/fidelity/refs/{GraphQL,GraphQLDark,Realtime,RealtimeDark}.png`, M7A-CONTEXT/PLAN, M4R-CONTEXT D45–D73, M6B-VERIFICATION.
Positions below are window-relative (ref x − 12). App window 1416×854.

## Verdicts

| # | Item | Verdict | Confidence |
|---|---|---|---|
| 1a | Realtime request line: kind switch + summary on the request line | **DEPART**: already prescribed (M7A-D21 + T18 contract). Mask/region only, no new decision | high |
| 1b | Realtime body: composer + Connection on top | **CONFORM**: no contract line puts them there, so it's a defect | high |
| 2 | GraphQL response body (7 compact lines vs pretty JSON + toolbar) | **DEPART** (M7A-D18, already decided). Mask the body | high |
| 3 | GraphQL docs aside (card list, right-aligned types, breadcrumb) | **CONFORM** the card list, width and fixture state. Docs bar = DEPART (M7A-D21). Breadcrumb tail and completion length = record M7A-D66, no mask | medium-high |
| 4 | GraphQL foot ("Variables: …", subscription text) | Subscription text **DEPART** (M7A-D21, mask `M8` exists). "Variables: …" **CONFORM** | high / medium |
| 5 | Sidebar of the 4 new pairs; AC-26.c list | **Amend AC-26.c** so it allows the same user-binding masks `main-light` uses. Not a USER question | high |
| 6 | 16 older pairs short by 0.3–0.7 % after M7A-D65 | Neither more cuts nor a tolerance. **Render the refs with the flush sidebar** (M7A-D67). `USER` only as a fallback, see below | medium-high |

Rules applied: `.omp/rules/ui-contrast-layout.md` (a departure needs a recorded decision; a faint fill alone is not a selection mark); M4R D45 threshold (user, unchanged); M4R D46 (user: masks only for native chrome and later-phase features); D64 (user: regions with their own boxes, "do not mask existing differences just to pass the gate"). Precedent: masks that cite a shipped user decision (D57, D59, D63, D65, D70, D73, M5B D39) have passed verification in every phase since M4R. M6B accepted a mask outside the AC text because a decision allowed it ("P3 mask D54 ngoài chữ của AC-21 (D54 cho phép)", `M6B-VERIFICATION.md:43`). Changes to the threshold were never auto-decided: D45a and D45c (auto) changed how refs are rendered and kept "ngưỡng D45 giữ nguyên".

---

## 1. Realtime layout

### 1a. Request line: DEPART, already decided
- Evidence: PLAN T18 contract (`M7A-01-PLAN.md:84`): "dòng request: `Segmented` kind, pill `aria-live`, URL, Connect/Disconnect, tóm tắt". CONTEXT D21 (`M7A-CONTEXT.md:406`) and AC-23 (`:73`): no toolbar title over a protocol request; "Connected … · … messages" goes on the request line after the status pill. The mockup puts both in the 44 px header (ref y 44–88, `WebSocket SSE MQTT Socket.IO` at right, caption after the title). D62 (user) replaced that header with the tab row.
- No new decision text. D21 + T18 already record it.
- Regions and masks (T19, `tools/fidelity/screens.json`, `realtime-light/dark`): split the `request line` region. App box of the `Segmented` → mask, reason `protocol switch on the request line: the mockup draws it in the 44 px header the app replaces with its tab row (M7A-D21, T18)`, phase `M7A-D21`. App box of `realtime-summary` → mask, reason `connection summary after the URL: the mockup shows it as the header caption (M7A-D21)`, phase `M7A-D21`. Pill + URL start, and the Disconnect button, each get a sub-region with their own app/ref boxes (D64).

### 1b. Body layout: CONFORM
- Evidence: D23 (`:408`) names the parts (log, "aside JSON đẹp", composer, thẻ Connection, collapsed Headers/Auth/Settings strip "trên log") but gives no position for the composer or the Connection card. T18 adds only "aside message gập dưới 1285 px". Neither CONTEXT nor PLAN puts the composer or Connection at the top. The artboard (ref) has the log in the left column (x 248–1115), the composer at the foot of that column (ref y≈740–880), and a 300 px aside (x 1116–1416) with `Message` and below it `Connection`. App capture: composer + Connection card at y 89–290 over the full width, message aside 279 px wide, shown only when a row is selected. The cause is `RealtimeEditor.svelte` `.top` block (lines ~283–300 markup, `.top` style "composer beside the Connection card").
- Changes:
  1. `app/ui/src/lib/components/protocols/MessageLog.svelte`: two optional snippet props, `foot?: Snippet` (rendered last in `.main`, under the rows) and `side?: Snippet` (rendered in the aside after the message detail). The aside renders when `detail || side`, so Connection shows before any row is selected (the artboard aside is always there). Aside width `calc(var(--s5) * 15)` (300 px, measured from ref separator x=1115). The fold under 1285 px (existing `@media (max-width: 1284px)` rule) is unchanged: the aside, now Message + Connection, folds under the list. M7B reuses the same two slots.
  2. `MessageLog.svelte` detail header: time caption right-aligned (`justify-content: space-between`), as on the ref (`Message … 23:14:10.881`). Line numbers on the pretty JSON through a CSS counter on per-line spans (`::before`), so the gutter adds no text. AC-24.f "JSON đẹp 5 dòng" tests read the text and stay green.
  3. `RealtimeEditor.svelte`: drop `.top`. Pass `Composer` as `foot` and `ConnectionCard` as `side` to `MessageLog`. For SSE, `foot` is omitted (AC-23.f: no composer). The collapsed `realtime-config-toggle` strip stays between the request line and the log (D23, mask `M7A-D23` stays).
  4. `ConnectionCard.svelte`: the `Connection` title becomes a section heading above the `Card` (as on the ref, where `Connection` sits like `Message`), not a row inside it. The Auth row is stacked: label on line 1, `realtime-connection-auth-source` below in `--fg-2` small (ref y≈370–395). The 300 px aside cannot hold it inline.
  5. `Composer.svelte`: format `Segmented` left and `Saved messages` pop-up right in the header row. `Send` moves to the bottom right under the text area with the `⌘↵` hint (kit `Kbd`, as Fixture GUI `Send ⌘↵`, `M7A-CONTEXT.md:47`).
  6. Fixture `app/ui/src/dev/screens/realtime.ts`: do not leave keyboard focus on the log (the capture shows the list's focus ring at x=1137 and y=371). Select row 5 and then move focus to `composer-text`, as the mockup implies (typed text).
- Mask: none. The status bar (the Realtime artboard draws none; its composer runs to the window foot) → exempt the app status bar box (app `248,826,1168,28`): `app status bar (M4R AC-14, D63): the Realtime artboard predates it and draws its composer to the window foot`. The `pane foot` region then pairs the app composer (28 px higher) with the ref composer through its own boxes (D64).
- Files outside T19's `[file:]`: `MessageLog.svelte`, `ConnectionCard.svelte`, `message-log.test.ts` if a structure pin breaks. Main amends the T19 file list.

## 2. GraphQL response body: DEPART (M7A-D18)
- Evidence: D18 (`:403`) "response = `ResponseViewer` không đổi". AC-21 (`:71`) "response = `ResponseViewer`". Fixture GUI (`:46`) says outright that the artboard's `… 46 more` stands for the 48-country answer ("body JSON của server GraphQL (`… 46 more` do fixture có 48 nước)"). The heatmap `diff/graphql-light.png` x 708–1128 is all text mismatch: pretty JSON with the Pretty/JSON/`$.json or jq`/icons toolbar against the ref's 7 compact lines. AC-26.c already lists `M7A-D18`. `ResponseViewer` is scored unchanged in `main-light`, `editor-details-light` and others, so masking it here loses no coverage.
- No new decision. Mask (both themes): app box = the ResponseViewer toolbar and body under its tab strip (app ≈ `708,129,420,665`, measured to the docs aside edge after item 3); ref box = the 7-line body (ref ≈ `722,129,433,170`). Reason `response body: the app keeps ResponseViewer (its view toolbar and the whole 48-country answer, pretty-printed); the mockup draws its own 7-line compact body ending "… 46 more" (M7A-D18; the viewer is scored in main-light and editor-details)`, phase `M7A-D18`.

## 3. GraphQL docs aside: CONFORM, with two recorded small departures
- Evidence: D22 (`:407`) and AC-22 (`:72`, `:230–237`) set the behaviour only: search, breadcrumb of `button`s, field → type rows, Markdown. Nothing prescribes the app's inline `code ID!` list. The Fixture GUI (`:46`) prescribes the visible state: "breadcrumb `Query › continent › Continent`, type `Country`, hàng `code ID!`, `name String!`, `capital String` (tô), `currency String`, `languages [Language!]!`; chân `From introspection · 18 types`". The capture differs from that contract in several places: crumb only `Country`, 10 rows (`fixture-data.ts:481–492` gives Country 10 fields), inline types, footer pinned to the aside foot, aside 288 px vs ref 260 px (separator ref x=1155). The captured caption `Schema loaded 23:01 · 18 types` overlaps the search field (y≈133–142), which breaks the "no overlapping" rule. The working-tree edit `flex: none` on `.bar`/`.find` (`GraphqlDocs.svelte`, uncommitted) targets that; re-capture to confirm.
- CONFORM changes:
  1. `GraphqlDocs.svelte` `fields` snippet: kit `Card` (`.box`, grouped, no list bullets). One row per field: name left (mono; a link to `openField` when the type is an object), type right-aligned (mono, `--accent`, a link to `openType`). Rows as tall as the ref (≈44 px). Args `(code: ID!)` muted after the name. Description as a second line inside the row. The marked row (`aria-current="true"`) uses `--sel-bg` + `--sel-mark` (contrast rule; the ref's faint fill alone is not allowed). The type heading (`Country`) stays above the card, the breadcrumb above it. `graphql-docs-source` comes right after the card (not pinned to the aside foot), as on the ref (y≈456). Keep the testids `graphql-docs-field` / `graphql-docs-crumb`.
  2. `GraphqlEditor.svelte` `.docs-aside`: `flex: 0 0 calc(var(--s5) * 13)` (260 px) instead of `calc(var(--s8) * 9)` (288 px).
  3. `GraphqlDocs.svelte` focus effect (lines ~71–76): when the docs already show `focus.type`, keep `trail` and only set `marked`. Otherwise reset to `[{type}]` as today. AC-22.g (docs open `Country`, `capital` marked) still holds. The user keeps the path they browsed.
  4. Fixture `app/ui/src/dev/screens/graphql.ts`: after Load, click `Query` (if needed) → `continent` → `countries`, then the completion `capital` (which now only marks the field). `fixture-data.ts` `Country`: the five artboard fields only (code, name, capital, currency, languages), per the Fixture GUI row list. `type_count` stays 18 (the type list is unchanged).
- DEPART (no new mask):
  - Docs bar (`Refetch Schema` + caption above the search) is D21 ("Refetch Schema ở thanh aside docs, chú thích Schema loaded …"). Mask the bar's app box, phase `M7A-D21`, reason `docs bar: Refetch Schema and the schema caption sit over the docs search; the mockup puts Refetch Schema in the 44 px header (M7A-D21)`. Score the rest of the aside as its own region with app box shifted down by the bar height (D64).
  - New decision **M7A-D66** (paste into CONTEXT, Decisions):
    > - M7A-D66: **Docs GraphQL và completion lệch artboard có chủ ý**: (a) breadcrumb gồm cả field dẫn tới và type đang xem (AC-22.c ghim `Query › continent › Continent` khi đang ở `Continent`), nên ở `Country` breadcrumb là `Query › continent › Continent › countries › Country` (artboard dừng ở `Continent`); (b) danh sách completion chỉ có mục khớp chữ đã gõ theo bộ lọc CodeMirror (`cap` → `capital`), artboard vẽ thêm `currency`, `continent` vốn không khớp. Không mask: phần lệch là chữ, nằm trong vùng chấm (AC-21.h). Auto-decided 2026-12-14 ở T19 (BA).

## 4. GraphQL foot
- Subscription text: **DEPART, already decided**. D21 says the hint shows only when the document has `subscription`, and says it is not supported. Fluent `graphql-subscription-hint` = "Subscriptions are not supported yet". The `M8` mask "subscription hint in the editor foot" exists. Change: the hint goes right-aligned in the foot (ref x≈457–708), so the `Variables` text takes the left as on the ref. Make sure the mask box covers both the app and ref text positions.
- "Variables: {…}": **CONFORM**. No contract line or decision drops it. It's cheap, and it shows the variables while the Query tab is open. Change `GraphqlEditor.svelte` foot: when the variables are not empty, add a left span `graphql-foot-variables` = `Variables: { $json }` with the variables text, whitespace collapsed to single spaces, one line, `…` + `title` when long (layout rule). New Fluent key en/vi in `locales/{en,vi}/protocols.ftl`. Under D47 the orchestrator (Main) adds it. Show the foot when either part is present. Fixture variables `{"continent": "AS"}` render as on the ref.
- Confidence: subscription high. Variables medium: it adds one string for a mockup detail. If Main prefers no new key in T19, the alternative is a recorded departure plus a mask (phase `M7A-D21`-style reason) that AC-26.c would also have to allow. Conforming is cheaper.

## 5. Sidebar of the 4 new pairs: amend AC-26.c (not USER)
- Evidence:
  - The sidebar differences come from shipped decisions marked `user` in `M4R-CONTEXT.md`: D70 (`:460`, compact sidebar: workspace in the traffic-light row, no Collections header, `+` beside Filter, 28 pt rows), D65 (`:455`, one selected style replacing the mockup's solid fill), D73 (`:463`, one-step indent), D63 (`:453`, coloured status bar). Also M5B D39 (tab counts, status chip). The Git bar is M10.
  - M7A-CONTEXT's own trap note (`:464`) says "artboard giao thức có trước D39/D62/D70 → dùng lại vùng/exempt/mask của `main-light`". AC-26.c's closed list contradicts this note. AC-26.c was written for the new phase's own masks and missed the inherited ones.
  - `main-light` carries those masks today (`screens.json`: `D70` ×30+, `D63` ×5, `M10`, `M12`, `M7B`). The new pairs carry none, so their `sidebar` region scores 77–80 % (REPORT `### graphql-light` …).
  - MQTT/SIO/SOAP rows are covered by D44 → `M8` (already in the list).
- Decision text: replace AC-26.c in CONTEXT:
  > - AC-26.c: mask của 4 cặp mới chỉ mang (1) lý do/phase của phase này: `native`, `M7A-D18`, `M7A-D20`, `M7A-D21`, `M7A-D23`, `M8`, `M7B`; hoặc (2) đúng mask/exempt mà `main-light` đang dùng cho quyết định `user` đã ship trước M7A — M4R `D57`, `D59`, `D62`/`D64`, `D63`, `D65`, `D70`, `D73`; M5B `D39`; phase sau `M10`, `M12` — chép nguyên lý do, chỉ trên đúng vùng tương ứng (sidebar, status bar, hàng tab, dải toolbar), đo lại hộp theo artboard giao thức; không mask nào khác. Vùng/hộp app của mọi cặp đo theo `M7A-D65` + M7A-D67 (ref sidebar sát mép).
- T19 work: copy `main-light`'s sidebar/status-bar masks and exempts (re-measured boxes: the protocol artboards have 8 Protocols rows and a Git bar) into `graphql-*` and `realtime-*`. Use tag `D65` for M4R's selected style, which is distinct from `M7A-D65`.
- The `user` decisions are binding and recorded. The only fix is to AC wording the orchestrator wrote (auto). So this is not a USER item.

## 6. Older pairs 0.3–0.7 % short: render refs with the flush sidebar (not USER)
- Cause (evidence):
  - The user's c051fd7d (M7A-D65) removed the sidebar's 7 px margin (`r-inset`). The app content column now starts at x=241 and is 7 px wider than every artboard's (mockup `tokens/mac.css:393` `.side{margin:var(--r-inset) …; flex-basis:240px}`).
  - Anything centred or proportional in that column moves by 3.5 px, a half pixel. REPORT `workspace-settings-light` "moved −3,+0 px by the flush sidebar", `monitors` "−7"/"−3". Glyphs on half pixels anti-alias differently, which is the "sub-pixel text in proportional table columns".
  - Drop per pair from M6B's evidence to now (`M6B-…/REPORT.md`): workspace-settings 98.99→97.74, editor-details 98.66→97.88, code-snippet SSIM 0.955→0.939. All 16 passed in M6B.
  - Region cuts can only fix whole-pixel moves. They cannot fix half-pixel AA, and each cut moves toward what D64 forbids. `screens.json` already has +57 k lines of uncommitted diff.
- Options:
  - (a) More cuts: cannot reach the cause.
  - (b) Recorded tolerance (< 98 % or SSIM < 0.95 for some pairs): changes M4R D45, a `user` decision. Never auto-decided before; D45a/D45c kept the threshold. Not decidable here.
  - (c) Restore the geometry by widening the sidebar 7 px: overrides the user's own layout result (M7A-D65 "không khôi phục sidebar nổi").
  - (d) **Chosen**: the D45c/M6B-D24 precedent (both `auto`: refs are re-rendered from mockup source, derived variants allowed). Render every ref with the floating sidebar turned flush, so the mockup's content column has the app's geometry.
- Decision text (paste into CONTEXT, Decisions):
  > - M7A-D67: **Ref render với sidebar sát mép (cách đo M7A-D65)**: `render-refs.sh` render mọi artboard với query `flush=1`; `dc-runtime.js` khi có `flush=1` nạp `tools/fidelity/flush-sidebar.css` ghi đè `.side` của `mac.css` (margin 0, bo góc 0, không `box-shadow`, viền phải hairline như app; `.win.inactive .side` không bóng) để cột nội dung của ref bắt đầu đúng x của app (241). Dòng sanity vẫn so bản render gốc (không `flush`) với PNG export. Mask sidebar `M7A-D65`, exempt "flush sidebar seams" và các vùng cắt chỉ để bù lệch 7 px bị bỏ; vùng quay về như trước M7A, hộp app = hộp ref ở mọi chỗ D62 không dời. Ngưỡng D45 giữ nguyên. Auto-decided 2026-12-14 ở T19 (BA), tiền lệ D45c, M6B D24.
- Changes:
  - New `tools/fidelity/flush-sidebar.css`.
  - `tools/fidelity/dc-runtime.js`: when `flush=1`, append the stylesheet link.
  - `tools/fidelity/render-refs.sh`: render each artboard twice, plain (sanity line only) and `?flush=1` (written to `refs/`). Variants append `&flush=1`.
  - Re-render all refs (Chrome is on the machine, `render-refs.sh`).
  - `screens.json`: drop the M7A-D65 masks, seam exempts and 7 px cuts for older pairs. The simplest base is HEAD's regions with content boxes moved 7 px left on both sides.
  - Then re-run `compare.py`.
  - These three tool files are T3's. Main adds them to T19 `[file:]`.
- Check before adopting: one pair (`workspace-settings-light`) rendered with `flush=1`. The ref's content left edge must equal the app's (column x 241 in both), and the pair must return to about its M6B score. If it does not, stop and report.
- The uncommitted `SplitPane.svelte` change (round the first pane to whole px) is a real blur fix for users. Keep it only if `main-light` and `editor-details-light` score no lower with it against the flush refs (the mockup does not round). That's measurement, not a product call.
- **USER fallback** (only if a pair is still below D45 after M7A-D67 and the residual has no layout cause): ask the user, with per-pair numbers: "Pair X is at P %/SSIM S after the reference renders with your flush sidebar, the rest is glyph anti-aliasing at a fractional x. Accept it with a recorded per-pair exception to D45, or should that screen's layout change?"

---

## Other defects in the captures (not among the 6 items; they cost gate points and contradict the contract)
1. Info row `Connected · subprotocol` lacks `chat.v2`. The engine emits the Open info message with an empty preview (`crates/engine/src/session.rs:395–415`, `note()` → `Bytes::new()`). `MessageLog.svelte:64` uses `m.preview` as the protocol, and the fixture copies the empty preview (`fixture-data.ts:636`). Fix where the data starts: the engine sends the negotiated subprotocol as the Open info preview (empty when none). History JSONL then carries it too (D35 says this message is the "Connected · subprotocol …" row). The fixture row gets `'chat.v2'`. For an empty preview, `realtime-log-open` needs a Fluent select variant ("Connected"); D47 → Main.
2. Summary `Connected 0:00 · 6 messages` vs Fixture GUI `Connected 4 min · 38 messages`:
   - Clock: the fixture never applies its `protocols.now` (`fixture-data.ts:69`). The store stamps `openedAt: Date.now()` (`session.ts:48`). The fixture stubs `Date.now` to 23:11:02.114 before `open` and to `protocols.now` (23:15:02) after.
   - Format: `elapsed()` (`RealtimeEditor.svelte:113`) gives `m:ss`; the artboard says `4 min`. Conform with `Intl.NumberFormat(lang, {style: 'unit', unit: 'minute', unitDisplay: 'short'})`, seconds unit under a minute. Tests only match `/^Connected .+ · \d+ messages$/` (`tests/acceptance/m7a/realtime.test.ts:94`).
   - Count: stays data-driven (6 non-info rows). Add to M7A-D66 or as a fixture note: "38 messages of the artboard is not reproducible from its 7-row log; the count shows the fixture log".
3. Connection `Auth` shows `No auth · from collection`; Fixture GUI says `Bearer · from collection`. Set Bearer auth on the fixture collection.
4. URL variables: GraphQL `{{countriesApi}}` is drawn red (undefined) and Realtime `{{chatHost}}` has no variable drawing. The ref shows both as defined-variable chips. Define `countriesApi`, `chatHost` in the fixture env `Development` (`fixture-data.ts` ~`:813`). In `RealtimeEditor.svelte` add the same `TemplateOverlay` the GraphQL URL uses (`GraphqlEditor.svelte:392`), keeping `realtime-url` + `title` (AC-27.b).
5. GraphQL kind pop-up shows `GraphQL`; D19 and AC-20.g say `GQL ▾`. A native `PopUp` shows the selected option's label, so use the short kind labels (`HTTP`, `GQL`, `WS`, `SSE`, from `kindLook`) for `kindOptions` (`GraphqlEditor.svelte:135`), as the method pop-up shows `GET`/`POST`.
6. Pane splits: GraphQL query/response/aside columns sit at app x 241/707/1128 vs ref 248/721/1155. The query editor's text starts 12 px further left (CodeMirror gutter shared with the scored HTTP editors) [INFERENCE: same gutter as main-light's body editor]. After item 3's 260 px aside, score editor, response and aside as separate regions with their own boxes (D64). Do not restyle the shared gutter for one artboard.

## Acceptance criteria for the conform work

| AC | Observable behaviour | How to verify |
|---|---|---|
| AC-F1 | At 1440×900 the Realtime fixture shows the log left, a 300 px aside right with `message-detail` above `connection-card`, and `composer` under the log rows in the left column. With no row selected, the aside still shows `connection-card`. | `?fixture=realtime&theme=light` in the dev server: aside right edge = window edge, `getBoundingClientRect` of `composer` bottom ≥ last log row bottom, `composer` right < aside left. A jsdom test in `realtime-editor.test.ts` that `connection-card` is present before any selection |
| AC-F2 | Below 1285 px the aside (Message + Connection) folds under the log, with no overlap and no clipped words | `node tools/fidelity/responsive.js --check` (`realtime`, `realtime-vi` at 1024/1285/1600) → 0 findings |
| AC-F3 | The SSE request shows no composer, and the aside still has Connection | AC-23.f test green + fixture `?fixture=realtime` with the SSE kind |
| AC-F4 | Docs aside is 260 px. `Country` shows a grouped card, one row per field, type right-aligned, `capital` row `aria-current="true"` with the `--sel-mark` ring. `graphql-docs-source` directly under the card. Crumbs = `Query`, `continent`, `Continent`, `countries`, `Country` | Fixture `?fixture=graphql`, DOM query of `graphql-docs-crumb` texts. `vitest run src/lib/components/protocols/graphql-docs.test.ts tests/acceptance/m7a/graphql.test.ts` green (AC-22.c/g unchanged) |
| AC-F5 | The docs caption and search field do not overlap at 1024/1285/1600 | `responsive.js --check` `graphql`, `graphql-vi` → 0 |
| AC-F6 | The GraphQL foot shows `Variables: {"continent": "AS"}` left and the subscription hint right. Long variables end in `…` with a `title` | Fixture, plus a unit test in the GraphQL editor test file |
| AC-F7 | 4 new pairs: every mask phase ∈ the amended AC-26.c list. Every pair ≥ 98 % / SSIM ≥ 0.95 | `python3 tools/fidelity/compare.py --evidence …/evidence/fidelity` exit 0, plus a jq over `screens.json` masks of the 4 ids |
| AC-F8 | Refs are rendered with `flush=1`. No `M7A-D65` mask or "flush sidebar seams" exempt remains. All 52 pairs pass at the D45 threshold | `render-refs.sh` output (sanity lines from the plain render) + `compare.py` 52/52 + `rg -c 'M7A-D65' tools/fidelity/screens.json` = 0 |
| AC-F9 | Realtime info row reads `Connected · subprotocol chat.v2`. The summary reads `Connected 4 min · 6 messages` in the fixture | Fixture DOM text; engine test in the `session_ws` module that the Open info preview = negotiated subprotocol |

## For Main (plan and CONTEXT edits this needs)
- CONTEXT: replace AC-26.c (item 5); add M7A-D66 and M7A-D67 (items 3 and 6). D55's NEEDS-CONFIRM still covers the `M7A-D18`/`M7A-D23` masks.
- PLAN T19 `[file:]` add: `MessageLog.svelte`, `ConnectionCard.svelte`, `Composer.svelte` (already), `app/ui/src/dev/fixture-data.ts`, `locales/{en,vi}/protocols.ftl` (one key + one select variant, D47 owner = Main), `tools/fidelity/{render-refs.sh,dc-runtime.js,flush-sidebar.css}`, `tools/fidelity/refs/*`. Engine `session.rs` (defect 1) is a small amendment to the T9/T10 area; it is the one Rust change, with an engine test.
- Order: item 6 first (refs change every score), then items 1, 3, 4 plus defects, then mask/region work, capture last (D43).
