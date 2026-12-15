//! `sendrook-template` resolve/analyze/references on hand-built requests and scopes.

#[path = "template/functions.rs"]
mod functions;

use std::collections::BTreeMap;

use sendrook_model::{
    Auth, Body, Diagnostic, Extra, Id, KeyValue, KvPart, MultipartPart, PartValue, RawLang,
    Request, RequestSettings, TemplateField, TemplateIssue, VarScopes, Variable, Variables,
};
use sendrook_template::{
    ChainValue, DynamicVar, ResendPolicy, Selector, TemplateValues, analyze, references, resolve,
};

fn request(url: &str) -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: "R".into(),
        method: "GET".into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

fn header(r: Request, name: &str, value: &str) -> Request {
    Request {
        headers: vec![KeyValue::new(name, value)],
        ..r
    }
}

fn raw(r: Request, text: &str) -> Request {
    Request {
        body: Body::raw(RawLang::Text, text),
        ..r
    }
}

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

fn var_off(key: &str, value: &str) -> Variable {
    Variable {
        enabled: false,
        ..var(key, value)
    }
}

fn var_prompt(key: &str, default: &str) -> Variable {
    Variable {
        prompt: true,
        ..var(key, default)
    }
}

fn globals(rows: Vec<Variable>) -> VarScopes {
    VarScopes {
        global: rows,
        ..VarScopes::default()
    }
}

fn map(pairs: &[(&str, &str)]) -> Variables {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Preview resolve: no dynamic source, no env, no responses.
fn preview(req: &Request, scopes: &VarScopes) -> (Request, Vec<TemplateIssue>) {
    let env = Variables::new();
    let resp = BTreeMap::new();
    let mut values = TemplateValues {
        dynamic: None,
        process_env: &env,
        responses: &resp,
        functions: None,
    };
    let out = resolve(req, scopes, &mut values);
    (out.request, out.issues)
}

/// Send resolve with a dynamic source returning `<kind>#<call number>`.
fn send(req: &Request, scopes: &VarScopes) -> (Request, Vec<TemplateIssue>, Vec<DynamicVar>) {
    let env = Variables::new();
    let resp = BTreeMap::new();
    let mut calls = Vec::new();
    let mut source = |d: DynamicVar| {
        calls.push(d);
        format!("{d:?}#{}", calls.len())
    };
    let mut values = TemplateValues {
        dynamic: Some(&mut source),
        process_env: &env,
        responses: &resp,
        functions: None,
    };
    let out = resolve(req, scopes, &mut values);
    (out.request, out.issues, calls)
}

fn with_code<'a>(issues: &'a [TemplateIssue], code: &str) -> Vec<&'a TemplateIssue> {
    issues
        .iter()
        .filter(|i| i.diagnostic.code == code)
        .collect()
}

fn body_text(r: &Request) -> &str {
    match &r.body {
        Body::Raw { text, .. } => text,
        other => panic!("not raw: {other:?}"),
    }
}

// ---------------------------------------------------------------- AC-02

#[test]
fn ac02_a_precedence_over_all_ten_layers() {
    let mut scopes = VarScopes {
        global: vec![var("host", "global")],
        collection: vec![var("host", "collection")],
        folders: vec![vec![var("host", "outer")], vec![var("host", "inner")]],
        environment: vec![var("host", "environment")],
        env_file: map(&[("host", "env_file")]),
        prompt: map(&[("host", "prompt")]),
        overrides: map(&[("host", "overrides")]),
        data: map(&[("host", "data")]),
        local: map(&[("host", "local")]),
    };
    let r = request("{{host}}");
    let mut seen = vec![preview(&r, &scopes).0.url];
    scopes.local.clear();
    seen.push(preview(&r, &scopes).0.url);
    scopes.data.clear();
    seen.push(preview(&r, &scopes).0.url);
    scopes.overrides.clear();
    seen.push(preview(&r, &scopes).0.url);
    scopes.prompt.clear();
    seen.push(preview(&r, &scopes).0.url);
    scopes.env_file.clear();
    seen.push(preview(&r, &scopes).0.url);
    scopes.environment.clear();
    seen.push(preview(&r, &scopes).0.url);
    scopes.folders.pop();
    seen.push(preview(&r, &scopes).0.url);
    scopes.folders.clear();
    seen.push(preview(&r, &scopes).0.url);
    scopes.collection.clear();
    seen.push(preview(&r, &scopes).0.url);
    assert_eq!(
        seen,
        [
            "local",
            "data",
            "overrides",
            "prompt",
            "env_file",
            "environment",
            "inner",
            "outer",
            "collection",
            "global"
        ]
    );
}

#[test]
fn ac02_c_disabled_rows_are_skipped() {
    let r = request("{{host}}");
    let scopes = VarScopes {
        collection: vec![var("host", "c")],
        environment: vec![var_off("host", "e")],
        ..VarScopes::default()
    };
    let (out, issues) = preview(&r, &scopes);
    assert_eq!(out.url, "c");
    assert!(issues.is_empty(), "{issues:?}");

    let scopes = VarScopes {
        collection: vec![var_off("host", "c")],
        environment: vec![var_off("host", "e")],
        ..VarScopes::default()
    };
    let (out, issues) = preview(&r, &scopes);
    assert_eq!(out.url, "{{host}}");
    let undef = with_code(&issues, "template.undefined");
    assert_eq!(undef.len(), 1, "{issues:?}");
    assert_eq!(undef[0].diagnostic.args["name"], "host");
}

#[test]
fn ac02_d_empty_value_is_defined() {
    let r = header(request("http://h/"), "Authorization", "Bearer {{token}}");
    let scopes = VarScopes {
        environment: vec![var("token", "")],
        ..VarScopes::default()
    };
    let (out, issues) = preview(&r, &scopes);
    assert_eq!(out.headers[0].value, "Bearer ");
    assert!(issues.is_empty(), "{issues:?}");
    assert!(analyze(&r, &scopes).is_empty());
}

#[test]
fn ac02_e_later_enabled_row_in_one_layer_wins() {
    let r = request("{{host}}");
    let (out, _) = preview(
        &r,
        &globals(vec![var("host", "first"), var("host", "second")]),
    );
    assert_eq!(out.url, "second");
}

#[test]
fn ac02_g_names_are_case_sensitive() {
    let r = request("{{Host}}");
    let (out, issues) = preview(&r, &globals(vec![var("host", "v")]));
    assert_eq!(out.url, "{{Host}}");
    let undef = with_code(&issues, "template.undefined");
    assert_eq!(undef.len(), 1, "{issues:?}");
    assert_eq!(undef[0].diagnostic.args["name"], "Host");
}

// ---------------------------------------------------------------- AC-05

#[test]
fn ac05_every_template_field_is_interpolated() {
    let mut r = request("{{v}}/u?x={{v}}");
    r.params = vec![KeyValue::new("p{{v}}", "q{{v}}")];
    r.headers = vec![KeyValue::new("X-{{v}}", "h{{v}}")];
    let scopes = globals(vec![var("v", "1")]);

    let (out, issues) = preview(&raw(r.clone(), "b{{v}}"), &scopes);
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(out.url, "1/u?x=1");
    assert_eq!(
        (out.params[0].key.as_str(), out.params[0].value.as_str()),
        ("p1", "q1")
    );
    assert_eq!(
        (out.headers[0].key.as_str(), out.headers[0].value.as_str()),
        ("X-1", "h1")
    );
    assert_eq!(body_text(&out), "b1");

    let form = Request {
        body: Body::form_urlencoded(vec![KeyValue::new("f{{v}}", "g{{v}}")]),
        ..r.clone()
    };
    match preview(&form, &scopes).0.body {
        Body::FormUrlencoded { fields, .. } => {
            assert_eq!(
                (fields[0].key.as_str(), fields[0].value.as_str()),
                ("f1", "g1")
            );
        }
        other => panic!("{other:?}"),
    }

    let multipart = Request {
        body: Body::multipart(vec![
            MultipartPart::new(
                "m{{v}}",
                PartValue::Text {
                    value: "t{{v}}".into(),
                    extra: Extra::new(),
                },
            ),
            MultipartPart::new(
                "file",
                PartValue::File {
                    path: "files/{{v}}.txt".into(),
                    content_type: None,
                    extra: Extra::new(),
                },
            ),
        ]),
        ..r.clone()
    };
    match preview(&multipart, &scopes).0.body {
        Body::Multipart { parts, .. } => {
            assert_eq!(parts[0].name, "m1");
            assert!(matches!(&parts[0].value, PartValue::Text { value, .. } if value == "t1"));
            assert!(
                matches!(&parts[1].value, PartValue::File { path, .. } if path == "files/1.txt")
            );
        }
        other => panic!("{other:?}"),
    }

    let binary = Request {
        body: Body::binary("bin/{{v}}.dat"),
        ..r
    };
    match preview(&binary, &scopes).0.body {
        Body::Binary { path, .. } => assert_eq!(path, "bin/1.dat"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ac05_a_variable_values_are_interpolated_recursively() {
    let r = request("{{base}}/users/{{id}}");
    let scopes = globals(vec![
        var("base", "{{scheme}}://127.0.0.1:8080"),
        var("scheme", "http"),
        var("id", "42"),
    ]);
    let (out, issues) = preview(&r, &scopes);
    assert_eq!(out.url, "http://127.0.0.1:8080/users/42");
    assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn ac05_f_name_and_description_untouched() {
    let mut r = request("http://h/{{x}}");
    r.name = "N {{x}}".into();
    r.description = "D {{x}} {{missing}}".into();
    let scopes = globals(vec![var("x", "1")]);
    let (out, issues) = preview(&r, &scopes);
    assert_eq!(out.url, "http://h/1");
    assert_eq!(out.name, "N {{x}}");
    assert_eq!(out.description, "D {{x}} {{missing}}");
    assert!(issues.is_empty(), "{issues:?}");
    assert!(analyze(&r, &scopes).is_empty());
}

fn chain_vars(depth: usize) -> Vec<Variable> {
    (1..=depth)
        .map(|i| {
            if i == depth {
                var(&format!("v{i}"), "end")
            } else {
                var(&format!("v{i}"), &format!("{{{{v{}}}}}", i + 1))
            }
        })
        .collect()
}

#[test]
fn ac05_g_recursion_depth_ten_resolves() {
    let r = request("{{v1}}");
    let (out, issues) = preview(&r, &globals(chain_vars(10)));
    assert_eq!(out.url, "end");
    assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn ac05_g_recursion_depth_eleven_warns_and_keeps_token() {
    let r = request("{{v1}}");
    let (out, issues) = preview(&r, &globals(chain_vars(11)));
    assert!(out.url.contains("{{"), "token kept: {}", out.url);
    assert!(!out.url.contains("end"), "{}", out.url);
    let rec = with_code(&issues, "template.recursion");
    assert!(!rec.is_empty(), "{issues:?}");
    assert!(rec[0].diagnostic.args.contains_key("name"));
    assert_eq!(rec[0].diagnostic.args["field"], "url");
}

#[test]
fn ac05_g_cycle_warns_keeps_token_and_returns() {
    let r = request("{{a}}");
    let (out, issues) = preview(&r, &globals(vec![var("a", "{{b}}"), var("b", "{{a}}")]));
    assert_eq!(out.url, "{{a}}");
    let rec = with_code(&issues, "template.recursion");
    assert!(!rec.is_empty(), "{issues:?}");
    assert_eq!(rec[0].diagnostic.args["name"], "a");
}

/// `v1` .. `v{depth}` where each value holds `fan` references to the next level.
fn fan_out_vars(depth: usize, fan: usize, leaf: &str) -> Vec<Variable> {
    (1..=depth)
        .map(|i| {
            if i == depth {
                var(&format!("v{i}"), leaf)
            } else {
                var(&format!("v{i}"), &format!("{{{{v{}}}}}", i + 1).repeat(fan))
            }
        })
        .collect()
}

#[test]
fn expansion_budget_caps_substitution_count_warns_once_and_keeps_token() {
    // 10^5 leaf substitutions: past the per-field budget, small output.
    let r = request("{{v1}}");
    let (out, issues) = preview(&r, &globals(fan_out_vars(6, 10, "x")));
    let rec = with_code(&issues, "template.recursion");
    assert_eq!(rec.len(), 1, "{} issues", issues.len());
    assert_eq!(rec[0].diagnostic.args["field"], "url");
    assert!(out.url.contains("{{v"), "token kept");
    assert!(out.url.len() <= 1 << 20, "{} bytes", out.url.len());
}

#[test]
fn expansion_budget_caps_nested_output_bytes_warns_and_keeps_token() {
    // 32 substitutions of a 64 KiB value = 2 MiB, over the 1 MiB budget.
    let r = raw(request("http://h/"), &"{{big}}".repeat(32));
    let scopes = globals(vec![var("big", &"x".repeat(64 * 1024))]);
    let (out, issues) = preview(&r, &scopes);
    let rec = with_code(&issues, "template.recursion");
    assert_eq!(rec.len(), 1, "{issues:?}");
    assert_eq!(rec[0].diagnostic.args["name"], "big");
    assert_eq!(rec[0].diagnostic.args["field"], "body");
    assert!(body_text(&out).contains("{{big}}"), "token kept");
    // At most 1 MiB of substituted bytes plus the kept `{{big}}` tokens.
    assert!(body_text(&out).len() <= (1 << 20) + 32 * "{{big}}".len());
}

#[test]
fn expansion_budget_ignores_large_literal_field_text() {
    // Field text itself is not substituted output: a 2 MiB body with one token resolves.
    let body = format!("{}{{{{v}}}}", "y".repeat(2 << 20));
    let r = raw(request("http://h/"), &body);
    let (out, issues) = preview(&r, &globals(vec![var("v", "ok")]));
    assert!(issues.is_empty(), "{issues:?}");
    assert!(body_text(&out).ends_with("ok"));
}

#[test]
fn expansion_budget_stops_exponential_fan_out_with_bounded_issues() {
    // 10^10 expansions without a budget; undefined leaves would warn each time.
    let r = request("{{v1}}");
    let scopes = globals(fan_out_vars(10, 10, "{{undefined_leaf}}"));
    let (out, issues) = preview(&r, &scopes);
    assert!(issues.len() <= 10_001, "{} issues", issues.len());
    assert_eq!(with_code(&issues, "template.recursion").len(), 1);
    assert!(out.url.len() <= 1 << 20);
    let a = analyze(&r, &scopes);
    assert!(a.len() <= 10_001, "{} issues", a.len());
    let refs = references(&r, &scopes);
    assert!(refs.responses.is_empty());
}

#[test]
fn expansion_budget_is_per_field() {
    // Each field alone stays under budget (10^3 substitutions); together they would not.
    let mut r = request("{{v1}}");
    r.headers = (0..20)
        .map(|i| KeyValue::new(format!("H{i}"), "{{v1}}"))
        .collect();
    let (out, issues) = preview(&r, &globals(fan_out_vars(4, 10, "x")));
    assert!(issues.is_empty(), "{} issues", issues.len());
    assert_eq!(out.url, "x".repeat(1000));
    assert!(out.headers.iter().all(|h| h.value.len() == 1000));
}

#[test]
fn single_value_over_the_byte_budget_is_inserted_verbatim() {
    // One value does not amplify: a 2 MiB `.body` and a 2 MiB `.env` value go in whole.
    let token = "{{response(\"Login\").body}}";
    let mut r = raw(request("http://h/"), token);
    r.headers = vec![KeyValue::new("X-Big", "{{big}}")];
    let scopes = globals(vec![var("big", "{{process.env.BIG}}")]);
    let refs = references(&r, &scopes);
    let body = "b".repeat(2 << 20);
    let env = map(&[("BIG", &"e".repeat(2 << 20))]);
    let resp = BTreeMap::from([(
        refs.responses[0].key.clone(),
        ChainValue::Value(body.clone()),
    )]);
    let mut values = TemplateValues {
        dynamic: None,
        process_env: &env,
        responses: &resp,
        functions: None,
    };
    let out = resolve(&r, &scopes, &mut values);
    assert!(out.issues.is_empty(), "{:?}", out.issues);
    assert_eq!(body_text(&out.request), body);
    assert_eq!(out.request.headers[0].value, env["BIG"]);
}

#[test]
fn one_value_over_the_byte_budget_goes_in_whatever_its_position() {
    let up = "{{response(\"Up\").body}}";
    let big = "b".repeat(2 << 20);
    for text in [
        format!("{{\"id\":\"{{{{$uuid}}}}\",\"data\":{up}}}"),
        format!("{{\"data\":{up},\"id\":\"{{{{$uuid}}}}\"}}"),
    ] {
        let r = raw(request("http://h/"), &text);
        let refs = references(&r, &VarScopes::default());
        let env = Variables::new();
        let resp = BTreeMap::from([(
            refs.responses[0].key.clone(),
            ChainValue::Value(big.clone()),
        )]);
        let mut source = |_| "U".to_string();
        let mut values = TemplateValues {
            dynamic: Some(&mut source),
            process_env: &env,
            responses: &resp,
            functions: None,
        };
        let out = resolve(&r, &VarScopes::default(), &mut values);
        assert!(out.issues.is_empty(), "{:?}", out.issues);
        let expected = text.replace(up, &big).replace("{{$uuid}}", "U");
        assert!(body_text(&out.request) == expected, "{text}");
    }
}

#[test]
fn only_one_value_per_field_skips_the_byte_budget() {
    let r = raw(request("http://h/"), "{{process.env.A}}{{process.env.B}}");
    let env = map(&[("A", &"a".repeat(2 << 20)), ("B", &"b".repeat(2 << 20))]);
    let resp = BTreeMap::new();
    let mut values = TemplateValues {
        dynamic: None,
        process_env: &env,
        responses: &resp,
        functions: None,
    };
    let out = resolve(&r, &VarScopes::default(), &mut values);
    let rec = with_code(&out.issues, "template.recursion");
    assert_eq!(rec.len(), 1, "{:?}", out.issues);
    assert_eq!(rec[0].diagnostic.args["name"], "process.env.B");
    assert_eq!(
        body_text(&out.request),
        env["A"].clone() + "{{process.env.B}}"
    );
}

#[test]
fn substitution_budget_names_an_env_token_by_its_full_name() {
    let r = request(&("{{a}}".repeat(10_000) + "{{process.env.X}}"));
    let (out, issues) = preview(&r, &globals(vec![var("a", "x")]));
    let rec = with_code(&issues, "template.recursion");
    assert_eq!(rec.len(), 1, "{issues:?}");
    assert_eq!(rec[0].diagnostic.args["name"], "process.env.X");
    assert!(out.url.ends_with("{{process.env.X}}"));
}

#[test]
fn expansion_budget_caps_repeated_large_values() {
    // 10^3 copies of a 64 KiB `.env` value = 64 MiB, over the 1 MiB budget.
    let r = request("{{v1}}");
    let scopes = globals(fan_out_vars(4, 10, "{{process.env.BIG}}"));
    let env = map(&[("BIG", &"e".repeat(64 * 1024))]);
    let resp = BTreeMap::new();
    let mut values = TemplateValues {
        dynamic: None,
        process_env: &env,
        responses: &resp,
        functions: None,
    };
    let out = resolve(&r, &scopes, &mut values);
    assert_eq!(with_code(&out.issues, "template.recursion").len(), 1);
    assert!(out.request.url.contains("{{"), "token kept");
    assert!(out.request.url.len() <= (1 << 20) + 1000 * "{{process.env.BIG}}".len());
}

#[test]
fn references_and_resolve_stop_at_the_same_point_near_the_byte_budget() {
    // `.env` values are known to `resolve` only, so the budget must not depend on them:
    // whatever `references` reaches, `resolve` reaches too, and the other way round.
    for pad in (1 << 20) - 24..(1 << 20) - 8 {
        for x in ["1", &"x".repeat(40)] {
            let r = request("{{a}}{{process.env.Y}}");
            let a = format!("{{{{process.env.X}}}}{}", "z".repeat(pad));
            let scopes = globals(vec![var("a", &a)]);
            let refs = references(&r, &scopes);
            let mut env = Variables::new();
            for (k, v) in [("X", x), ("Y", "y")] {
                if refs.process_env.contains(k) {
                    env.insert(k.into(), v.into());
                }
            }
            let resp = BTreeMap::new();
            let mut values = TemplateValues {
                dynamic: None,
                process_env: &env,
                responses: &resp,
                functions: None,
            };
            let out = resolve(&r, &scopes, &mut values);
            let at = format!("pad {pad}, X len {}", x.len());
            assert!(
                with_code(&out.issues, "template.undefined").is_empty(),
                "{at}: {:?}",
                out.issues
            );
            let stopped = !with_code(&out.issues, "template.recursion").is_empty();
            assert_eq!(stopped, !refs.process_env.contains("Y"), "{at}");
            if !stopped {
                assert!(
                    out.request.url.starts_with(x) && out.request.url.ends_with('y'),
                    "{at}"
                );
            }
        }
    }
}

#[test]
fn ac05_h_whitespace_trimmed_unclosed_and_empty_literal() {
    let mut r = request("http://h/{{ host }}/{{host}}");
    r.headers = vec![
        KeyValue::new("X-Open", "a {{host"),
        KeyValue::new("X-Empty", "b {{}} c"),
    ];
    let scopes = globals(vec![var("host", "v")]);
    let (out, issues) = preview(&r, &scopes);
    assert_eq!(out.url, "http://h/v/v");
    assert_eq!(out.headers[0].value, "a {{host");
    assert_eq!(out.headers[1].value, "b {{}} c");
    assert!(issues.is_empty(), "{issues:?}");
    assert!(analyze(&r, &scopes).is_empty());
}

#[test]
fn ac05_i_dynamic_value_inserted_verbatim() {
    let r = raw(request("http://h/"), "{{$uuid}}");
    let env = Variables::new();
    let resp = BTreeMap::new();
    let mut source = |_: DynamicVar| "{{x}}".to_string();
    let mut values = TemplateValues {
        dynamic: Some(&mut source),
        process_env: &env,
        responses: &resp,
        functions: None,
    };
    let out = resolve(&r, &globals(vec![var("x", "no")]), &mut values);
    assert_eq!(body_text(&out.request), "{{x}}");
    assert!(out.issues.is_empty(), "{:?}", out.issues);
}

#[test]
fn ac05_i_process_env_value_inserted_verbatim() {
    let r = raw(
        request("http://h/"),
        "{{process.env.HOME}}|{{ process.env.KEY }}",
    );
    let env = map(&[("HOME", "{{x}}"), ("KEY", "k")]);
    let resp = BTreeMap::new();
    let mut values = TemplateValues {
        dynamic: None,
        process_env: &env,
        responses: &resp,
        functions: None,
    };
    let out = resolve(&r, &globals(vec![var("x", "no")]), &mut values);
    assert_eq!(body_text(&out.request), "{{x}}|k");
    assert!(out.issues.is_empty(), "{:?}", out.issues);
}

#[test]
fn ac05_i_response_value_inserted_verbatim() {
    let r = raw(request("http://h/"), "{{response(\"Login\").body.token}}");
    let scopes = globals(vec![var("x", "no")]);
    let refs = references(&r, &scopes);
    assert_eq!(refs.responses.len(), 1, "{refs:?}");
    let env = Variables::new();
    let resp = BTreeMap::from([(
        refs.responses[0].key.clone(),
        ChainValue::Value("{{x}}".into()),
    )]);
    let mut values = TemplateValues {
        dynamic: None,
        process_env: &env,
        responses: &resp,
        functions: None,
    };
    let out = resolve(&r, &scopes, &mut values);
    assert_eq!(body_text(&out.request), "{{x}}");
    assert!(out.issues.is_empty(), "{:?}", out.issues);
}

#[test]
fn missing_chain_value_issue_carries_its_diagnostic_and_keeps_token() {
    let text = "a {{response(\"Login\").status}}";
    let r = raw(request("http://h/"), text);
    let scopes = VarScopes::default();
    let refs = references(&r, &scopes);
    assert_eq!(refs.responses.len(), 1, "{refs:?}");
    let d = Diagnostic::new("template.chain_missing", "no response").arg("ref", "Login");
    let env = Variables::new();
    let resp = BTreeMap::from([(
        refs.responses[0].key.clone(),
        ChainValue::Missing(d.clone()),
    )]);
    let mut values = TemplateValues {
        dynamic: None,
        process_env: &env,
        responses: &resp,
        functions: None,
    };
    let out = resolve(&r, &scopes, &mut values);
    assert_eq!(body_text(&out.request), text);
    assert_eq!(out.issues.len(), 1, "{:?}", out.issues);
    assert_eq!(out.issues[0].diagnostic, d);
    assert_eq!(out.issues[0].field, TemplateField::Body);
}

// ---------------------------------------------------------------- AC-06

#[test]
fn ac06_b_issue_spans_are_utf8_bytes() {
    let r = header(request("http://h/"), "X-A", "é {{missing}}");
    let issues = analyze(&r, &VarScopes::default());
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(
        issues[0].field,
        TemplateField::Header {
            index: 0,
            part: KvPart::Value
        }
    );
    assert_eq!((issues[0].start, issues[0].end), (3, 14));
    assert_eq!(issues[0].diagnostic.code, "template.undefined");
    let args = &issues[0].diagnostic.args;
    assert_eq!(args["name"], "missing");
    assert_eq!(args["field"], "header.value");
    assert_eq!(args["index"], "0");

    let r = request("😀{{x}}");
    let issues = analyze(&r, &VarScopes::default());
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].field, TemplateField::Url);
    assert_eq!((issues[0].start, issues[0].end), (4, 9));
    assert!(!issues[0].diagnostic.args.contains_key("index"));
}

#[test]
fn ac06_c_unknown_dynamic_warns_and_keeps_token() {
    let r = raw(request("http://h/"), "{{$nope}}");
    let (out, issues, calls) = send(&r, &VarScopes::default());
    assert_eq!(body_text(&out), "{{$nope}}");
    assert!(calls.is_empty(), "{calls:?}");
    let w = with_code(&issues, "template.unknown_dynamic");
    assert_eq!(w.len(), 1, "{issues:?}");
    assert_eq!(w[0].diagnostic.args["name"], "$nope");
    assert_eq!(w[0].diagnostic.args["field"], "body");
    assert_eq!((w[0].start, w[0].end), (0, 9));

    let a = analyze(&r, &VarScopes::default());
    assert_eq!(with_code(&a, "template.unknown_dynamic").len(), 1, "{a:?}");
}

#[test]
fn malformed_response_warns_invalid_response_and_keeps_token() {
    let bad = [
        "{{response(\"Login\").token}}",
        "{{response(\"Login\").headers(\"x\")}}",
        "{{response(\"Login\")}}",
        "{{ response(\"L\", \"exprd:5\").status }}",
        "{{response(\"\").status}}",
    ];
    for token in bad {
        let r = header(request("http://h/"), "X-T", token);
        let (out, issues, _) = send(&r, &VarScopes::default());
        assert_eq!(out.headers[0].value, token);
        let w = with_code(&issues, "template.invalid_response");
        assert_eq!(w.len(), 1, "{token}: {issues:?}");
        let args = &w[0].diagnostic.args;
        let mut keys: Vec<&str> = args.keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["field", "index", "name"], "{token}");
        assert_eq!(args["name"], token[2..token.len() - 2].trim());
        assert_eq!(args["field"], "header.value");
        assert_eq!(args["index"], "0");
        assert_eq!((w[0].start, w[0].end), (0, token.len() as u32));
        let a = analyze(&r, &VarScopes::default());
        assert_eq!(with_code(&a, "template.invalid_response").len(), 1, "{a:?}");
        assert!(references(&r, &VarScopes::default()).responses.is_empty());
    }
}

#[test]
fn ac06_d_each_occurrence_is_one_issue() {
    let r = request("{{m}}/{{m}}");
    let (out, issues) = preview(&r, &VarScopes::default());
    assert_eq!(out.url, "{{m}}/{{m}}");
    let w = with_code(&issues, "template.undefined");
    assert_eq!(w.len(), 2, "{issues:?}");
    let mut spans: Vec<_> = w.iter().map(|i| (i.start, i.end)).collect();
    spans.sort();
    assert_eq!(spans, [(0, 5), (6, 11)]);
    assert_eq!(analyze(&r, &VarScopes::default()).len(), 2);
}

#[test]
fn undefined_warning_field_and_index_args_for_every_field() {
    let mut r = request("{{u}}");
    r.params = vec![KeyValue::new("a", "b"), KeyValue::new("{{pk}}", "{{pv}}")];
    r.headers = vec![KeyValue::new("{{hn}}", "{{hv}}")];
    let fields = |body: Body| {
        let req = Request { body, ..r.clone() };
        let mut got: Vec<(String, String, Option<String>, TemplateField)> =
            analyze(&req, &VarScopes::default())
                .into_iter()
                .map(|i| {
                    let a = &i.diagnostic.args;
                    assert_eq!(i.diagnostic.code, "template.undefined");
                    (
                        a["name"].clone(),
                        a["field"].clone(),
                        a.get("index").cloned(),
                        i.field,
                    )
                })
                .collect();
        got.sort_by(|x, y| x.0.cmp(&y.0));
        got
    };
    let s = |v: &str| v.to_string();
    let base = vec![
        (
            s("hn"),
            s("header.name"),
            Some(s("0")),
            TemplateField::Header {
                index: 0,
                part: KvPart::Key,
            },
        ),
        (
            s("hv"),
            s("header.value"),
            Some(s("0")),
            TemplateField::Header {
                index: 0,
                part: KvPart::Value,
            },
        ),
        (
            s("pk"),
            s("param.key"),
            Some(s("1")),
            TemplateField::Param {
                index: 1,
                part: KvPart::Key,
            },
        ),
        (
            s("pv"),
            s("param.value"),
            Some(s("1")),
            TemplateField::Param {
                index: 1,
                part: KvPart::Value,
            },
        ),
        (s("u"), s("url"), None, TemplateField::Url),
    ];
    let with = |extra: Vec<(String, String, Option<String>, TemplateField)>| {
        let mut all = base.clone();
        all.extend(extra);
        all.sort_by(|x, y| x.0.cmp(&y.0));
        all
    };

    assert_eq!(
        fields(Body::raw(RawLang::Json, "{\"a\": {{b}}}")),
        with(vec![(s("b"), s("body"), None, TemplateField::Body)])
    );
    assert_eq!(
        fields(Body::form_urlencoded(vec![
            KeyValue::new("x", "y"),
            KeyValue::new("{{fk}}", "{{fv}}")
        ])),
        with(vec![
            (
                s("fk"),
                s("form.key"),
                Some(s("1")),
                TemplateField::Form {
                    index: 1,
                    part: KvPart::Key
                }
            ),
            (
                s("fv"),
                s("form.value"),
                Some(s("1")),
                TemplateField::Form {
                    index: 1,
                    part: KvPart::Value
                }
            ),
        ])
    );
    assert_eq!(
        fields(Body::multipart(vec![
            MultipartPart::new(
                "{{mk}}",
                PartValue::Text {
                    value: "{{mv}}".into(),
                    extra: Extra::new()
                }
            ),
            MultipartPart::new(
                "f",
                PartValue::File {
                    path: "{{mp}}".into(),
                    content_type: None,
                    extra: Extra::new()
                }
            ),
        ])),
        with(vec![
            (
                s("mk"),
                s("multipart.key"),
                Some(s("0")),
                TemplateField::Multipart {
                    index: 0,
                    part: KvPart::Key
                }
            ),
            (
                s("mp"),
                s("multipart.path"),
                Some(s("1")),
                TemplateField::Multipart {
                    index: 1,
                    part: KvPart::Path
                }
            ),
            (
                s("mv"),
                s("multipart.value"),
                Some(s("0")),
                TemplateField::Multipart {
                    index: 0,
                    part: KvPart::Value
                }
            ),
        ])
    );
    assert_eq!(
        fields(Body::binary("{{bp}}")),
        with(vec![(
            s("bp"),
            s("binary.path"),
            None,
            TemplateField::BinaryPath
        )])
    );
}

// ---------------------------------------------------------------- AC-07

#[test]
fn ac07_a_each_dynamic_occurrence_calls_the_source_once() {
    let r = raw(
        request("http://h/"),
        "{{$uuid}}|{{$uuid}}|{{$timestamp}}|{{$randomInt}}",
    );
    let (out, issues, calls) = send(&r, &VarScopes::default());
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(calls.len(), 4, "{calls:?}");
    let parts: Vec<&str> = body_text(&out).split('|').collect();
    assert_eq!(parts.len(), 4, "{parts:?}");
    assert!(parts[0].starts_with("Uuid#"), "{parts:?}");
    assert!(parts[1].starts_with("Uuid#"), "{parts:?}");
    assert_ne!(parts[0], parts[1]);
    assert!(parts[2].starts_with("Timestamp#"), "{parts:?}");
    assert!(parts[3].starts_with("RandomInt#"), "{parts:?}");
}

#[test]
fn ac07_d_preview_and_analyze_keep_dynamic_literal() {
    let r = raw(request("{{h}}/{{ $timestamp }}"), "{{$uuid}}");
    let scopes = globals(vec![var("h", "v")]);
    let (out, issues) = preview(&r, &scopes);
    assert_eq!(out.url, "v/{{ $timestamp }}");
    assert_eq!(body_text(&out), "{{$uuid}}");
    assert!(issues.is_empty(), "{issues:?}");
    assert!(analyze(&r, &scopes).is_empty());
}

#[test]
fn ac07_e_variable_holding_dynamic_generates_per_occurrence() {
    let r = raw(request("http://h/"), "{{rid}}-{{rid}}");
    let (out, issues, calls) = send(&r, &globals(vec![var("rid", "{{$uuid}}")]));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(calls, [DynamicVar::Uuid, DynamicVar::Uuid]);
    let (a, b) = body_text(&out).split_once('-').expect("two values");
    assert!(a.starts_with("Uuid#") && b.starts_with("Uuid#"), "{a} {b}");
    assert_ne!(a, b);
}

// ---------------------------------------------------------------- AC-15.g

#[test]
fn ac15_g_unanswered_prompt_stays_literal_without_warning() {
    let mut r = header(request("http://h/"), "X-Otp", "{{otp}}");
    r.headers.push(KeyValue::new("X-B", "{{b}}"));
    let scopes = globals(vec![var_prompt("otp", ""), var("b", "1")]);
    let (out, issues) = preview(&r, &scopes);
    assert_eq!(out.headers[0].value, "{{otp}}");
    assert_eq!(out.headers[1].value, "1");
    assert!(issues.is_empty(), "{issues:?}");
    assert!(analyze(&r, &scopes).is_empty());
}

#[test]
fn answered_prompt_resolves_to_the_answer() {
    let r = header(request("http://h/"), "X-Otp", "{{otp}}");
    let scopes = VarScopes {
        global: vec![var_prompt("otp", "")],
        prompt: map(&[("otp", "123")]),
        ..VarScopes::default()
    };
    assert_eq!(preview(&r, &scopes).0.headers[0].value, "123");
}

// ---------------------------------------------------------------- references

#[test]
fn references_lists_env_keys_responses_and_unanswered_prompts() {
    let mut r = request("{{process.env.HOST}}/{{otp}}/{{pin}}/{{ans}}");
    r.headers = vec![
        KeyValue::new("A", "{{response(\"A/B\", \"expired:5\").header(\"X\")}}"),
        KeyValue::new(
            "B",
            "{{response(\"Login\", \"missing\").body(\"$.items[0].id\")}}",
        ),
        KeyValue::new("C", "{{response(\"Login\").status}}"),
        KeyValue::new("D", "{{response(\"Login\", \"never\").body}}"),
        KeyValue::new("E", "{{response(\"Login\").body.a.b}}"),
    ];
    let scopes = VarScopes {
        global: vec![
            var_prompt("otp", ""),
            var_prompt("pin", ""),
            var_prompt("ans", ""),
            var_prompt("unused", ""),
        ],
        prompt: map(&[("pin", "1")]),
        overrides: map(&[("ans", "2")]),
        ..VarScopes::default()
    };
    let refs = references(&r, &scopes);
    assert_eq!(refs.process_env.into_iter().collect::<Vec<_>>(), ["HOST"]);
    assert_eq!(refs.prompts.into_iter().collect::<Vec<_>>(), ["otp"]);
    let got: Vec<_> = refs
        .responses
        .iter()
        .map(|e| (e.target.as_str(), e.resend, e.selector.clone()))
        .collect();
    for want in [
        (
            "A/B",
            ResendPolicy::Expired { minutes: 5 },
            Selector::Header("X".into()),
        ),
        (
            "Login",
            ResendPolicy::Missing,
            Selector::BodyPath("$.items[0].id".into()),
        ),
        ("Login", ResendPolicy::Never, Selector::Status),
        ("Login", ResendPolicy::Never, Selector::Body),
        (
            "Login",
            ResendPolicy::Never,
            Selector::BodyPath("$.a.b".into()),
        ),
    ] {
        assert!(got.contains(&want), "missing {want:?} in {got:?}");
    }
}

#[test]
fn prompt_overridden_by_a_higher_plain_row_is_not_a_prompt() {
    let r = request("{{otp}}");
    let scopes = VarScopes {
        global: vec![var_prompt("otp", "")],
        environment: vec![var("otp", "e")],
        ..VarScopes::default()
    };
    assert!(references(&r, &scopes).prompts.is_empty());
    assert_eq!(preview(&r, &scopes).0.url, "e");
}
