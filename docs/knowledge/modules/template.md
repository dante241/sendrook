# sendrook-template

`{{…}}` templates: pure (no IO, clock, RNG, async). Depends only on `sendrook-model` without its `gen` feature (see [model.md](model.md)); only `sendrook-engine` may depend on it (`allowed` in `crates/engine/tests/layering.rs`). The engine supplies everything impure through `TemplateValues`.

## API
- `tokenize(text) -> Vec<Token { kind: TokenKind, name, start, end }>` (UTF-8 bytes). `{{` without `}}` is plain text; with nested openers the innermost `{{` wins. Kinds: `Variable` (`{{name}}`, trimmed), `Dynamic` (`{{$uuid}}`, `{{$timestamp}}`, `{{$randomInt}}` → `DynamicVar`), `Env` (`{{process.env.KEY}}`), `Response` (`{{response("<ref>"[, "<resend>"]).<sel>}}`), `InvalidResponse` (a malformed `response(...)`: stays literal + `template.invalid_response {name, field, index?}`), `Invalid` (any other malformed token: left as is, no warning).
- `resolve(&Request, &VarScopes, &mut TemplateValues) -> TemplateResolution { request, issues }`: interpolates URL, enabled params, header names + values, raw body, form fields, multipart names/text values/file paths, binary path. Never name or description.
- `analyze(&Request, &VarScopes) -> Vec<TemplateIssue>`: static warnings only (no dynamic values, no responses).
- `references(&Request, &VarScopes) -> References { process_env, responses: Vec<ResponseExpr>, prompts }`: what the engine must supply before `resolve`.
- `TemplateValues { dynamic: Option<&mut dyn FnMut(DynamicVar) -> String>, process_env, responses: &BTreeMap<String, ChainValue> }`. `dynamic: None` = preview: dynamic tokens stay literal, no warning.

## Rules
- Winning definition per name (`winners`): scopes in `VarScopes` order, disabled rows skipped, later row of the same layer wins. Names are case-sensitive; an empty value is defined.
- Undefined variable or `process.env.KEY` → token kept literally + `template.undefined {name, field, index?}`; unknown `$x` → `template.unknown_dynamic`. Values containing templates expand recursively up to `MAX_DEPTH` (10); a cycle or deeper → `template.recursion`, token kept.
- Per-field expansion budget (reset for every field in `Ctx::request`): at most `MAX_SUBSTITUTIONS` (10 000) token substitutions and `MAX_SUBSTITUTED_BYTES` (1 MiB) of substituted text. One leaf value larger than 1 MiB per field (`big_value`) goes in verbatim and uncounted, wherever it sits; every other value counts. Exceeding either budget → one `template.recursion` for that field (`Ctx::exhaust`, env tokens named `process.env.X`); the offending token and the rest of the field stay literal. `references()` and `resolve()` stop at the same point.
- A `prompt` variable is never substituted here: it is recorded in `References.prompts` and stays literal (the engine decides whether that is an error).
- Each `$…` occurrence calls `dynamic` again (fresh value per occurrence).
- `response(...)`: `<resend>` absent / `"never"` → `ResendPolicy::Never`, `"missing"`, `"expired:<minutes>"`. Selectors (`Selector`): `.status`, `.header("Name")`, `.body`, `.body.<path>` (= JSONPath `$.<path>`), `.body("$…")`. `ResponseExpr.key` is the trimmed token text, the key of `TemplateValues.responses`; `ChainValue::Missing(diagnostic)` keeps the token and adds that warning. A key missing from `responses` stays literal without warning.
- Diagnostics carry only names, field labels, indexes — never values. `index` of a header warning is the position in whatever `request.headers` the caller passed (see [engine.md](engine.md#variables-environments-chaining)).

## Want to change X → touch
| Want | Change |
|---|---|
| New dynamic variable | `DynamicVar` + `dynamic_var` → engine `real_dynamic` → TS `tokenizeTemplate` stays generic (`$name`) |
| New selector | `Selector` + `parse_response` → engine `chain::select` |
| New template field | `Ctx::request` + `TemplateField` (model) → engine `field_text` |
| Tokenizer change | `tokenize` **and** `app/ui/src/lib/template-tokens.ts` (`tokenizeTemplate`); both are checked against `crates/template/tests/fixtures/tokens.json` |

## Traps
- Offsets are UTF-8 bytes here; anything sent to the UI goes through `utf16_span` (engine `to_utf16`).
- Adding IO, time or randomness here breaks `ac08_b_template_is_pure` and the layering test.

## Verify
`cargo test -p sendrook-template` (`--test it -- template:: fixture::`), `pnpm -C app/ui test src/lib/template-tokens`.
