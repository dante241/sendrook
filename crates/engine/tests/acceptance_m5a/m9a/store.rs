//! AC-03.a–j, AC-04.a–i, AC-12.c: spec files of the workspace listed, read, saved,
//! created, renamed and deleted through the engine.

use std::fs;

use sendrook_workspace::{SPEC_FILE_LIMIT, spec_revision};

use super::support::*;

/// The AC-03 tree.
async fn tree_fx() -> Fx {
    fx(&[
        (USERS, USERS_SPEC),
        (PETS, PETS_V1),
        ("specs/sub/old.json", PETS_SWAGGER2),
        ("specs/notes.txt", "notes"),
        ("specs/.hidden.yaml", PETS_V1),
        ("specs/.tmp123.yaml", PETS_V1),
        ("specs/readme.yaml", "title: x\n"),
    ])
    .await
}

fn no_tmp_files(fx: &Fx) {
    for e in fs::read_dir(fx.path("specs")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        assert!(!name.starts_with(".tmp"), "left over {name}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_a_list_has_four_entries_sorted_by_path() {
    let fx = tree_fx().await;
    let paths: Vec<String> = fx
        .engine
        .spec_list()
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.path)
        .collect();
    assert_eq!(
        paths,
        [
            "specs/pets.yaml",
            "specs/readme.yaml",
            "specs/sub/old.json",
            "specs/users.openapi.yaml"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_b_users_entry_has_version_counts_and_revision() {
    let fx = tree_fx().await;
    let e = fx.entry(USERS).await;
    assert_eq!(e.name, "users.openapi.yaml");
    assert_eq!(e.version.as_deref(), Some("3.1.0"));
    assert_eq!((e.errors, e.warnings), (1, 2));
    let re = regex::Regex::new("^[0-9a-f]{16}$").unwrap();
    assert!(re.is_match(&e.revision), "{}", e.revision);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_c_readme_is_not_openapi_old_json_is_swagger_2() {
    let fx = tree_fx().await;
    let readme = fx.entry("specs/readme.yaml").await;
    assert_eq!((readme.version, readme.errors), (None, 1));
    let old = fx.entry("specs/sub/old.json").await;
    assert_eq!(old.version.as_deref(), Some("2.0"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_d_read_returns_the_file_bytes_and_the_listed_revision() {
    let fx = tree_fx().await;
    let listed = fx.entry(USERS).await;
    let read = fx.engine.spec_read(USERS).await.unwrap();
    assert_eq!(read.path, USERS);
    assert_eq!(read.text.as_bytes(), fs::read(fx.path(USERS)).unwrap());
    assert_eq!(read.revision, listed.revision);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_e_no_specs_folder_lists_nothing() {
    let fx = fx(&[]).await;
    assert_eq!(fx.engine.spec_list().await.unwrap(), vec![]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_f_paths_outside_specs_are_invalid() {
    let fx = tree_fx().await;
    for path in [
        "../sendrook.yaml",
        "/etc/hosts",
        "specs/../x.yaml",
        "collections/a.yaml",
    ] {
        let e = fx.engine.spec_read(path).await.unwrap_err();
        assert_eq!(
            err(e),
            ("spec.path_invalid".into(), args(&[("path", path)]))
        );
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac03_g_symlink_out_of_the_root_is_invalid_and_not_listed() {
    let fx = tree_fx().await;
    let outside = fx.tmp.path().join("outside.yaml");
    fs::write(&outside, PETS_V1).unwrap();
    std::os::unix::fs::symlink(&outside, fx.path("specs/link.yaml")).unwrap();
    let e = fx.engine.spec_read("specs/link.yaml").await.unwrap_err();
    assert_eq!(err(e).0, "spec.path_invalid");
    let list = fx.engine.spec_list().await.unwrap();
    assert!(list.iter().all(|e| e.path != "specs/link.yaml"), "{list:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_h_missing_spec_is_not_found() {
    let fx = tree_fx().await;
    let e = fx.engine.spec_read("specs/missing.yaml").await.unwrap_err();
    assert_eq!(
        err(e),
        (
            "spec.not_found".into(),
            args(&[("path", "specs/missing.yaml")])
        )
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_i_too_large_and_not_utf8_are_refused() {
    let fx = fx(&[]).await;
    fx.put("specs/big.yaml", b"");
    let big = fs::OpenOptions::new()
        .write(true)
        .open(fx.path("specs/big.yaml"))
        .unwrap();
    big.set_len(SPEC_FILE_LIMIT + 1).unwrap();
    let e = fx.engine.spec_read("specs/big.yaml").await.unwrap_err();
    let bytes = (SPEC_FILE_LIMIT + 1).to_string();
    let max = SPEC_FILE_LIMIT.to_string();
    assert_eq!(
        err(e),
        (
            "spec.too_large".into(),
            args(&[("bytes", &bytes), ("max", &max)])
        )
    );
    fx.put("specs/bin.yaml", &[0xff, 0xfe, 0x00]);
    let e = fx.engine.spec_read("specs/bin.yaml").await.unwrap_err();
    assert_eq!(
        err(e),
        ("spec.not_utf8".into(), args(&[("path", "specs/bin.yaml")]))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_j_not_utf8_entry_is_listed_without_lint() {
    let bytes = [0xff, 0xfe, b'a'];
    let fx = fx(&[]).await;
    fx.put("specs/bin.yaml", &bytes);
    let e = fx.entry("specs/bin.yaml").await;
    assert_eq!((e.version, e.errors, e.warnings), (None, 1, 0));
    assert_eq!(e.revision, spec_revision(&bytes));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_oversized_entry_is_listed_without_lint() {
    let fx = fx(&[]).await;
    fx.put("specs/big.yaml", b"");
    fs::OpenOptions::new()
        .write(true)
        .open(fx.path("specs/big.yaml"))
        .unwrap()
        .set_len(SPEC_FILE_LIMIT + 1)
        .unwrap();
    let e = fx.entry("specs/big.yaml").await;
    assert_eq!((e.version, e.errors, e.warnings), (None, 0, 0));
    let e = fx.engine.spec_read("specs/big.yaml").await.unwrap_err();
    assert_eq!(err(e).0, "spec.too_large");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_a_save_writes_the_text_atomically_with_a_new_revision() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let read = fx.engine.spec_read(PETS).await.unwrap();
    let text2 = format!("{}\n# keep me\n", read.text);
    let rev = fx
        .engine
        .spec_save(PETS, &text2, Some(&read.revision))
        .await
        .unwrap();
    assert_ne!(rev, read.revision);
    assert_eq!(fs::read(fx.path(PETS)).unwrap(), text2.as_bytes());
    assert_eq!(fx.engine.spec_read(PETS).await.unwrap().revision, rev);
    no_tmp_files(&fx);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_b_comments_key_order_and_anchors_are_kept() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let read = fx.engine.spec_read(PETS).await.unwrap();
    let text = "# top\nopenapi: 3.0.3\npaths: {}\ninfo: &i\n  version: 1.0.0\n  title: T\nx-copy: *i # same\n";
    fx.engine
        .spec_save(PETS, text, Some(&read.revision))
        .await
        .unwrap();
    assert_eq!(fx.text(PETS), text);
    assert_eq!(fx.engine.spec_read(PETS).await.unwrap().text, text);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_c_save_over_an_outside_change_is_refused() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let read = fx.engine.spec_read(PETS).await.unwrap();
    fx.put(PETS, PETS_V2.as_bytes());
    let e = fx
        .engine
        .spec_save(PETS, PETS_V3, Some(&read.revision))
        .await
        .unwrap_err();
    assert_eq!(
        err(e),
        ("spec.changed_on_disk".into(), args(&[("path", PETS)]))
    );
    assert_eq!(fx.text(PETS), PETS_V2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_d_save_without_revision_overwrites() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    fx.engine.spec_read(PETS).await.unwrap();
    fx.put(PETS, PETS_V2.as_bytes());
    fx.engine.spec_save(PETS, PETS_V3, None).await.unwrap();
    assert_eq!(fx.text(PETS), PETS_V3);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_e_create_writes_the_starter_text_that_lints_clean() {
    let fx = fx(&[]).await;
    let created = fx.engine.spec_create("Users API").await.unwrap();
    assert_eq!(created.path, "specs/users-api.yaml");
    assert!(
        created.text.starts_with("openapi: 3.1.0\ninfo:\n  title: "),
        "{}",
        created.text
    );
    assert!(
        created
            .text
            .contains("\n  version: 1.0.0\nservers:\n  - url: http://localhost:8080\npaths: {}"),
        "{}",
        created.text
    );
    assert_eq!(fx.text("specs/users-api.yaml"), created.text);
    let lint = sendrook_spec::lint(&created.text);
    assert_eq!((lint.errors, lint.warnings), (0, 0), "{lint:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_f_second_create_of_the_same_name_gets_a_suffix() {
    let fx = fx(&[]).await;
    fx.engine.spec_create("Users API").await.unwrap();
    let second = fx.engine.spec_create("Users API").await.unwrap();
    assert_eq!(second.path, "specs/users-api-2.yaml");
    assert!(fx.path("specs/users-api.yaml").is_file());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_g_rename_keeps_the_extension_refuses_existing_and_missing() {
    let fx = fx(&[(USERS, USERS_SPEC)]).await;
    fx.engine.spec_create("Users API").await.unwrap();
    let path = fx
        .engine
        .spec_rename("specs/users-api.yaml", "Accounts")
        .await
        .unwrap();
    assert_eq!(path, "specs/accounts.yaml");
    assert!(fx.path("specs/accounts.yaml").is_file());
    assert!(!fx.path("specs/users-api.yaml").exists());
    let e = fx.engine.spec_rename(USERS, "Accounts").await.unwrap_err();
    assert_eq!(
        err(e),
        (
            "spec.exists".into(),
            args(&[("path", "specs/accounts.yaml")])
        )
    );
    let e = fx
        .engine
        .spec_rename("specs/nope.yaml", "Other")
        .await
        .unwrap_err();
    assert_eq!(err(e).0, "spec.not_found");
    let renamed = fx.engine.spec_rename(USERS, "People").await.unwrap();
    assert_eq!(renamed, "specs/people.yaml");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_h_delete_moves_the_file_to_the_trash() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    fx.engine.spec_delete(PETS).await.unwrap();
    assert!(!fx.path(PETS).exists());
    let got = fx.bin.got.lock().unwrap().clone();
    assert!(
        got.iter().any(|p| p.ends_with("specs/pets.yaml")),
        "{got:?}"
    );
    let list = fx.engine.spec_list().await.unwrap();
    assert!(list.iter().all(|e| e.path != PETS), "{list:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_i_invalid_names_are_refused_by_create_and_rename() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    for name in ["", "  ", "../x", "a/b", "a\\b", "a\u{7}b"] {
        let e = fx.engine.spec_create(name).await.unwrap_err();
        assert_eq!(
            err(e),
            ("spec.path_invalid".into(), args(&[("path", name)])),
            "create {name:?}"
        );
        let e = fx.engine.spec_rename(PETS, name).await.unwrap_err();
        assert_eq!(
            err(e),
            ("spec.path_invalid".into(), args(&[("path", name)])),
            "rename {name:?}"
        );
    }
    assert_eq!(fx.text(PETS), PETS_V1);
}
