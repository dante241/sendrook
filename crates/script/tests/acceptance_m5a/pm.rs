//! The `pm.*` API at runtime level: variables (AC-06), `pm.request` in a post-response
//! script (AC-07.e), `pm.response`, `pm.test` and `pm.expect` (AC-08), and the Postman
//! request object of `pm.sendRequest` (AC-12.d).

use sendrook_model::TestSource;
use sendrook_script::{VarScope, VarWrite};

use crate::support::*;

fn write(scope: VarScope, key: &str, value: Option<&str>) -> VarWrite {
    VarWrite {
        scope,
        key: key.into(),
        value: value.map(str::to_string),
    }
}

fn same(a: &VarWrite, b: &VarWrite) -> bool {
    format!("{:?}", a.scope) == format!("{:?}", b.scope) && a.key == b.key && a.value == b.value
}

#[test]
fn ac06_a_environment_set_seen_by_variables_and_recorded() {
    let mut job = pre_job(&[
        "pm.environment.set(\"lastUser\", \"A\"); console.log(pm.variables.get(\"lastUser\"));",
    ]);
    job.vars.environment = vars(&[("lastUser", "")]);
    job.vars.resolved = vars(&[("lastUser", "")]);
    let o = run(&job);
    clean(&o);
    assert_eq!(logs(&o), ["A"]);
    let want = write(VarScope::Environment, "lastUser", Some("A"));
    assert!(o.writes.iter().any(|w| same(w, &want)), "{:?}", o.writes);
}

#[test]
fn ac06_b_variables_get_follows_precedence() {
    let mut job = pre_job(&[
        "console.log(pm.variables.get(\"x\")); pm.variables.set(\"x\", \"l\"); console.log(pm.variables.get(\"x\"));",
    ]);
    job.vars.global = vars(&[("x", "g")]);
    job.vars.collection = vars(&[("x", "c")]);
    job.vars.environment = vars(&[("x", "e")]);
    job.vars.resolved = vars(&[("x", "e")]);
    let o = run(&job);
    clean(&o);
    assert_eq!(logs(&o), ["e", "l"]);
}

#[test]
fn ac06_c_writes_visible_to_later_scripts_and_unset() {
    let o = run(&pre_job(&[
        "pm.environment.set(\"k\", \"v\");",
        "console.log(pm.environment.get(\"k\")); pm.environment.unset(\"k\"); console.log(String(pm.environment.get(\"k\")));",
    ]));
    clean(&o);
    assert_eq!(logs(&o), ["v", "undefined"]);
    let writes: Vec<VarWrite> = vec![
        write(VarScope::Environment, "k", Some("v")),
        write(VarScope::Environment, "k", None),
    ];
    assert_eq!(o.writes.len(), 2, "{:?}", o.writes);
    assert!(
        o.writes.iter().zip(&writes).all(|(a, b)| same(a, b)),
        "{:?}",
        o.writes
    );
}

#[test]
fn ac06_d_collection_variables_and_globals_scopes() {
    let mut job = pre_job(&[concat!(
        "console.log(pm.collectionVariables.get(\"calls\"), pm.collectionVariables.has(\"calls\"), pm.globals.has(\"g\"));\n",
        "pm.collectionVariables.set(\"calls\", \"1\"); pm.globals.set(\"g\", \"2\");\n",
        "console.log(pm.collectionVariables.get(\"calls\"), pm.globals.get(\"g\"), pm.globals.has(\"g\"));\n",
        "pm.collectionVariables.unset(\"calls\"); pm.globals.unset(\"g\");\n",
        "console.log(pm.collectionVariables.has(\"calls\"), pm.globals.has(\"g\"));",
    )]);
    job.vars.collection = vars(&[("calls", "0")]);
    let o = run(&job);
    clean(&o);
    assert_eq!(logs(&o), ["0 true false", "1 2 true", "false false"]);
    let want = [
        write(VarScope::Collection, "calls", Some("1")),
        write(VarScope::Global, "g", Some("2")),
        write(VarScope::Collection, "calls", None),
        write(VarScope::Global, "g", None),
    ];
    assert_eq!(o.writes.len(), 4, "{:?}", o.writes);
    assert!(
        o.writes.iter().zip(&want).all(|(a, b)| same(a, b)),
        "{:?}",
        o.writes
    );
}

#[test]
fn ac06_e_non_string_values_become_strings() {
    let o = run(&pre_job(&[
        "pm.variables.set(\"x\", 5); console.log(typeof pm.variables.get(\"x\"), pm.variables.get(\"x\"), pm.variables.has(\"x\"), pm.variables.has(\"y\"));",
    ]));
    clean(&o);
    assert_eq!(logs(&o), ["string 5 true false"]);
}

#[test]
fn ac06_f_info_of_the_job() {
    let code = "console.log(pm.info.eventName, pm.info.requestName, pm.info.requestId, pm.info.iteration);";
    let o = run(&pre_job(&[code]));
    clean(&o);
    assert_eq!(logs(&o), [format!("prerequest Echo user {REQUEST_ID} 0")]);
    let o = run(&post_job(&[code], ok_json("{}")));
    clean(&o);
    assert_eq!(logs(&o), [format!("test Echo user {REQUEST_ID} 0")]);
}

#[test]
fn ac06_g_unknown_environment_key_is_undefined() {
    let o = run(&pre_job(&[
        "console.log(String(pm.environment.get(\"nope\")));",
    ]));
    clean(&o);
    assert_eq!(logs(&o), ["undefined"]);
}

#[test]
fn ac07_e_assigning_request_url_after_the_response_is_harmless() {
    let o = run(&post_job(
        &["pm.request.url = \"http://127.0.0.1:9/elsewhere\";"],
        ok_json("{}"),
    ));
    clean(&o);
    assert!(o.request.is_none());
}

#[test]
fn ac08_a_response_fields() {
    let o = run(&post_job(
        &[concat!(
            "console.log(pm.response.code, pm.response.status, pm.response.responseTime);\n",
            "console.log(pm.response.headers.get(\"x-custom\"), pm.response.headers.get(\"CONTENT-TYPE\"));\n",
            "console.log(pm.response.text(), pm.response.json().token);",
        )],
        response(
            200,
            "OK",
            &[("Content-Type", "application/json"), ("X-Custom", "yes")],
            br#"{"token":"tk-1"}"#,
        ),
    ));
    clean(&o);
    assert_eq!(
        logs(&o),
        [
            "200 OK 12",
            "yes application/json",
            "{\"token\":\"tk-1\"} tk-1"
        ]
    );
}

#[test]
fn ac08_b_json_of_non_json_body_throws() {
    let o = run(&post_job(
        &["pm.test(\"parses\", () => pm.response.json());"],
        response(200, "OK", &[], b"ok"),
    ));
    clean(&o);
    assert_eq!(verdicts(&o.tests), [("parses".to_string(), false)]);
    assert!(o.tests[0].error.as_deref().is_some_and(|e| !e.is_empty()));
}

#[test]
fn ac08_c_missing_status_test_fails_with_chai_message() {
    let o = run(&post_job(
        &[COLLECTION_POST, MISSING_POST],
        response(404, "Not Found", &[], b""),
    ));
    clean(&o);
    assert_eq!(
        verdicts(&o.tests),
        [
            ("collection ok".to_string(), true),
            ("found".to_string(), false)
        ]
    );
    assert_eq!(
        o.tests[1].error.as_deref(),
        Some("expected response to have status code 200 but got 404")
    );
}

/// Each D19 assertion with one passing and one failing case: `(name, passes, expression)`.
const ASSERTIONS: &[(&str, bool, &str)] = &[
    ("equal pass", true, "pm.expect(200).to.equal(200)"),
    ("equal fail", false, "pm.expect(404).to.equal(200)"),
    ("eq pass", true, "pm.expect(1).to.eq(1)"),
    ("eq fail", false, "pm.expect(1).to.eq(2)"),
    ("equals pass", true, "pm.expect(1).to.equals(1)"),
    ("equals fail", false, "pm.expect(1).to.equals(2)"),
    ("eql pass", true, "pm.expect({a: [1]}).to.eql({a: [1]})"),
    ("eql fail", false, "pm.expect({a: [1]}).to.eql({a: [2]})"),
    ("a pass", true, "pm.expect(\"s\").to.be.a(\"string\")"),
    ("a fail", false, "pm.expect(1).to.be.a(\"string\")"),
    ("an pass", true, "pm.expect([]).to.be.an(\"array\")"),
    ("an fail", false, "pm.expect({}).to.be.an(\"array\")"),
    ("include pass", true, "pm.expect([1, 2]).to.include(2)"),
    ("include fail", false, "pm.expect([1, 2]).to.include(3)"),
    ("contain pass", true, "pm.expect(\"abc\").to.contain(\"b\")"),
    (
        "contain fail",
        false,
        "pm.expect(\"abc\").to.contain(\"z\")",
    ),
    ("includes pass", true, "pm.expect(\"abc\").includes(\"a\")"),
    ("includes fail", false, "pm.expect(\"abc\").includes(\"z\")"),
    ("contains pass", true, "pm.expect([1]).contains(1)"),
    ("contains fail", false, "pm.expect([1]).contains(2)"),
    (
        "property pass",
        true,
        "pm.expect({a: 1}).to.have.property(\"a\", 1)",
    ),
    (
        "property fail",
        false,
        "pm.expect({a: 1}).to.have.property(\"b\")",
    ),
    ("above pass", true, "pm.expect(2).to.be.above(1)"),
    ("above fail", false, "pm.expect(1).to.be.above(2)"),
    ("gt pass", true, "pm.expect(2).to.be.gt(1)"),
    ("gt fail", false, "pm.expect(1).to.be.gt(1)"),
    ("below pass", true, "pm.expect(1).to.be.below(2)"),
    ("below fail", false, "pm.expect(2).to.be.below(1)"),
    ("lt pass", true, "pm.expect(1).to.be.lt(2)"),
    ("lt fail", false, "pm.expect(2).to.be.lt(2)"),
    ("least pass", true, "pm.expect(2).to.be.at.least(2)"),
    ("least fail", false, "pm.expect(1).to.be.at.least(2)"),
    ("gte pass", true, "pm.expect(2).to.be.gte(2)"),
    ("gte fail", false, "pm.expect(1).to.be.gte(2)"),
    ("most pass", true, "pm.expect(2).to.be.at.most(2)"),
    ("most fail", false, "pm.expect(3).to.be.at.most(2)"),
    ("lte pass", true, "pm.expect(2).to.be.lte(2)"),
    ("lte fail", false, "pm.expect(3).to.be.lte(2)"),
    (
        "lengthOf pass",
        true,
        "pm.expect([1, 2]).to.have.lengthOf(2)",
    ),
    (
        "lengthOf fail",
        false,
        "pm.expect([1, 2]).to.have.lengthOf(3)",
    ),
    ("match pass", true, "pm.expect(\"abc\").to.match(/b/)"),
    ("match fail", false, "pm.expect(\"abc\").to.match(/z/)"),
    ("oneOf pass", true, "pm.expect(2).to.be.oneOf([1, 2])"),
    ("oneOf fail", false, "pm.expect(3).to.be.oneOf([1, 2])"),
    ("ok pass", true, "pm.expect(1).to.be.ok"),
    ("ok fail", false, "pm.expect(0).to.be.ok"),
    ("true pass", true, "pm.expect(true).to.be.true"),
    ("true fail", false, "pm.expect(false).to.be.true"),
    ("false pass", true, "pm.expect(false).to.be.false"),
    ("false fail", false, "pm.expect(true).to.be.false"),
    ("null pass", true, "pm.expect(null).to.be.null"),
    ("null fail", false, "pm.expect(1).to.be.null"),
    (
        "undefined pass",
        true,
        "pm.expect(undefined).to.be.undefined",
    ),
    ("undefined fail", false, "pm.expect(1).to.be.undefined"),
    ("empty pass", true, "pm.expect([]).to.be.empty"),
    ("empty fail", false, "pm.expect([1]).to.be.empty"),
    ("exist pass", true, "pm.expect(1).to.exist"),
    ("exist fail", false, "pm.expect(null).to.exist"),
    (
        "chain words",
        true,
        "pm.expect(1).to.be.been.is.that.which.and.has.have.with.at.of.same.equal(1)",
    ),
];

#[test]
fn ac08_d_every_assertion_passes_and_fails_with_chai_messages() {
    let code: String = ASSERTIONS
        .iter()
        .map(|(name, _, expr)| format!("pm.test({name:?}, () => {{ {expr}; }});\n"))
        .collect();
    let o = run(&post_job(&[&code], ok_json("{}")));
    clean(&o);
    let want: Vec<(String, bool)> = ASSERTIONS
        .iter()
        .map(|(n, p, _)| (n.to_string(), *p))
        .collect();
    assert_eq!(verdicts(&o.tests), want);
    for t in o.tests.iter().filter(|t| !t.passed) {
        assert!(
            t.error
                .as_deref()
                .is_some_and(|e| e.starts_with("expected ")),
            "{t:?}"
        );
    }
    let error_of = |name: &str| {
        o.tests
            .iter()
            .find(|t| t.name == name)
            .and_then(|t| t.error.clone())
    };
    assert_eq!(
        error_of("equal fail").as_deref(),
        Some("expected 404 to equal 200")
    );
    assert_eq!(
        error_of("include fail").as_deref(),
        Some("expected [ 1, 2 ] to include 3")
    );
}

#[test]
fn ac08_e_not_inverts_result_and_message() {
    let o = run(&post_job(
        &[
            "pm.test(\"same\", () => pm.expect(1).to.not.equal(1)); pm.test(\"differs\", () => pm.expect(1).to.not.equal(2));",
        ],
        ok_json("{}"),
    ));
    clean(&o);
    assert_eq!(
        verdicts(&o.tests),
        [("same".to_string(), false), ("differs".to_string(), true)]
    );
    assert_eq!(
        o.tests[0].error.as_deref(),
        Some("expected 1 to not equal 1")
    );
}

#[test]
fn ac08_f_test_source_owner_and_time() {
    let o = run(&post_job(&["pm.test(\"t\", () => {});"], ok_json("{}")));
    clean(&o);
    assert_eq!(o.tests.len(), 1);
    assert_eq!(o.tests[0].source, TestSource::Script);
    assert_eq!(o.tests[0].owner, LOCATION);
    assert!(o.tests[0].elapsed_us > 0);
}

#[test]
fn ac08_g_header_and_ok_assertions() {
    let code = concat!(
        "pm.test(\"has header\", () => pm.response.to.have.header(\"X-Custom\"));\n",
        "pm.test(\"lacks header\", () => pm.response.to.have.header(\"X-None\"));\n",
        "pm.test(\"is ok\", () => pm.response.to.be.ok);",
    );
    let o = run(&post_job(
        &[code],
        response(201, "Created", &[("X-Custom", "1")], b""),
    ));
    clean(&o);
    assert_eq!(
        verdicts(&o.tests),
        [
            ("has header".to_string(), true),
            ("lacks header".to_string(), false),
            ("is ok".to_string(), true)
        ]
    );
    let o = run(&post_job(
        &["pm.test(\"is ok\", () => pm.response.to.be.ok);"],
        response(404, "Not Found", &[], b""),
    ));
    assert_eq!(verdicts(&o.tests), [("is ok".to_string(), false)]);
}

#[test]
fn ac08_h_body_over_8_mib_is_cut_with_a_warning() {
    let big = vec![b'a'; 9 * 1024 * 1024];
    let o = run(&post_job(
        &["console.log(pm.response.text().length);"],
        response(200, "OK", &[], &big),
    ));
    clean(&o);
    assert_eq!(logs(&o), [(8 * 1024 * 1024).to_string()]);
    assert_eq!(
        with_code(&o.warnings, "script.body_truncated").len(),
        1,
        "{:?}",
        o.warnings
    );
}

#[test]
fn ac12_d_send_request_takes_a_postman_request_object() {
    let mut host = Recorder::new();
    let o = sendrook_script::run(
        &pre_job(&[concat!(
            "pm.sendRequest({url: \"http://127.0.0.1:9/echo\", method: \"POST\", ",
            "header: [{key: \"X-Obj\", value: \"1\"}], body: {mode: \"raw\", raw: \"{\\\"k\\\":\\\"v\\\"}\"}}, ",
            "(err, res) => console.log(err === null, res.code));",
        )]),
        &mut host,
        &sendrook_script::Limits::default(),
        &never,
    );
    clean(&o);
    assert_eq!(logs(&o), ["true 200"]);
    assert_eq!(host.specs.len(), 1);
    let spec = &host.specs[0];
    assert_eq!(spec.url, "http://127.0.0.1:9/echo");
    assert_eq!(spec.method, "POST");
    let headers = format!("{:?}", spec.headers);
    assert!(
        headers.contains("X-Obj") && headers.contains('1'),
        "{headers}"
    );
    assert_eq!(spec.body_raw.as_deref(), Some(r#"{"k":"v"}"#));
}
