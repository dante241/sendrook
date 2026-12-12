//! `sendrook run`: targets, flags and human output (AC-16.a–i).

use std::fs;

use super::support::*;

#[test]
fn ac16_a_collection_prints_one_line_per_request_then_a_summary() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(SHOP)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let lines = request_lines(&out);
    assert_eq!(lines.len(), 4, "{lines:#?}");
    for (name, method) in [
        ("Get customer", "GET"),
        ("Create order", "POST"),
        ("Stats", "GET"),
        ("Binary", "GET"),
    ] {
        let line = line_of(&out, name).unwrap_or_else(|| panic!("no line for {name}"));
        assert!(line.contains(method) && line.contains("200"), "{line}");
    }
    let text = stdout(&out);
    assert!(has_line(&text, "[test] pass status 200"), "{text}");
    assert!(has_line(&text, "[test] pass echo customer"), "{text}");
    let last = text.lines().rfind(|l| !l.trim().is_empty()).unwrap();
    assert!(
        !last.starts_with("[test]") && !lines.iter().any(|l| l == last),
        "{text}"
    );
}

#[test]
fn ac16_b_workspace_root_stops_at_the_prompt() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path("")]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr(&out));
    assert!(line_of(&out, "Get customer").is_some(), "{}", stdout(&out));
    assert!(line_of(&out, "Needs prompt").is_some(), "{}", stdout(&out));
    for name in ["Never", "Slow", "After"] {
        assert_eq!(line_of(&out, name), None, "{}", stdout(&out));
    }
}

#[test]
fn ac16_c_folder_and_request_file_targets() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(CUSTOMERS)]);
    assert_eq!(request_lines(&out).len(), 1, "{}", stdout(&out));
    let out = fx.run(&[&fx.path(GET_CUSTOMER)]);
    assert_eq!(request_lines(&out).len(), 1, "{}", stdout(&out));
}

#[test]
fn ac16_d_folder_flag_is_repeatable() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(SHOP), "--folder", "Admin"]);
    let lines = request_lines(&out);
    assert_eq!(lines.len(), 2, "{lines:#?}");
    assert!(
        lines[0].contains("Stats") && lines[1].contains("Binary"),
        "{lines:#?}"
    );
    let out = fx.run(&[&fx.path(SHOP), "--folder", "Admin", "--folder", "Customers"]);
    assert_eq!(request_lines(&out).len(), 3, "{}", stdout(&out));
}

#[test]
fn ac16_e_iterations_and_delay() {
    let fx = Shop::new();
    let out = fx.run(&[
        &fx.path(SHOP),
        "--iterations",
        "2",
        "--delay-request",
        "100",
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(request_lines(&out).len(), 8, "{}", stdout(&out));
    let hits = fx.server.hits();
    assert_eq!(hits.len(), 8);
    for pair in hits.windows(2) {
        let gap = pair[1].at - pair[0].at;
        assert!(gap.as_millis() >= 100, "gap {gap:?}");
    }
}

#[test]
fn ac16_f_failed_tests_and_errors_are_reported() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(BROKEN)]);
    let text = stdout(&out);
    assert!(
        has_line(
            &text,
            "[test] fail found: expected response to have status code 200 but got 404"
        ),
        "{text}"
    );
    let err = stderr(&out);
    assert!(err.contains("error[template.prompt_required]"), "{err}");
    assert!(
        err.lines().any(|l| l.starts_with("error[script.error]")),
        "{err}"
    );
}

#[test]
fn ac16_g_errors_before_the_run_send_nothing() {
    let fx = Shop::new();
    let empty = fx.tmp.path().join("empty-dir");
    fs::create_dir_all(&empty).unwrap();
    let bad = fx.tmp.path().join("bad.csv");
    fs::write(&bad, "customer,tier\nacme,gold\nglobex,silver,extra\n").unwrap();
    let shop = fx.path(SHOP);
    let shop = shop.as_str();
    let cases: [(Vec<&str>, &str); 4] = [
        (
            vec![empty.to_str().unwrap(), "--env", "Staging"],
            "run.not_a_target",
        ),
        (
            vec![shop, "--folder", "Nope", "--env", "Staging"],
            "run.folder_not_found",
        ),
        (vec![shop, "--env", "Nope"], "env.not_found"),
        (
            vec![shop, "--data", bad.to_str().unwrap(), "--env", "Staging"],
            "run.data_invalid",
        ),
    ];
    for (args, code) in cases {
        let out = fx.run_raw(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
        assert!(
            stderr(&out).contains(&format!("error[{code}]")),
            "{args:?}: {}",
            stderr(&out)
        );
    }
    assert_eq!(fx.server.count(), 0);
}

#[test]
fn ac16_h_bad_flag_values_are_refused_by_the_parser() {
    let fx = Shop::new();
    for args in [["--iterations", "0"], ["--reporter", "xml"]] {
        let out = fx.run(&[&fx.path(SHOP), args[0], args[1]]);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
    }
    assert_eq!(fx.server.count(), 0);
}

#[test]
fn ac16_i_summary_follows_the_language() {
    let fx = Shop::new();
    let summary = |lang: &str| {
        let out = fx.run(&[&fx.path(SHOP), "--lang", lang]);
        let text = stdout(&out);
        text.lines()
            .rfind(|l| !l.trim().is_empty())
            .unwrap()
            .to_string()
    };
    let (en, vi) = (summary("en"), summary("vi"));
    assert_ne!(en, vi);
    // Some literal word of the vi message shows up in the vi summary.
    let words: Vec<String> = ftl_message("vi", "cli-run-summary")
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() > 2 && w.chars().any(|c| !c.is_ascii()))
        .map(str::to_string)
        .collect();
    assert!(
        words.iter().any(|w| vi.contains(w.as_str())),
        "{vi} / {words:?}"
    );
}
