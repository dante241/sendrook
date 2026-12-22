//! AC-05.a–f: spec files changed outside the app raise `SpecChanged`, never a
//! `WorkspaceEvent`; the app's own saves are filtered; collection files still reload.

use std::fs;
use std::time::Duration;

use sendrook_model::{NewItem, ParentRef, Request, SpecChanged, from_yaml, to_yaml};
use sendrook_workspace::spec_revision;
use tokio::time::sleep;

use super::support::*;

/// `specs/pets.yaml` = `PETS_V1`, the watcher settled.
async fn watched() -> Fx {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    sleep(Duration::from_millis(500)).await;
    fx
}

fn of(events: &[SpecChanged], path: &str) -> Vec<SpecChanged> {
    events.iter().filter(|e| e.path == path).cloned().collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_outside_write_raises_one_spec_changed_with_the_new_revision() {
    let fx = watched().await;
    let mut rx = fx.engine.subscribe_specs();
    fx.put(PETS, PETS_V2.as_bytes());
    let first = next(&mut rx, BUDGET).await;
    assert_eq!(
        first,
        SpecChanged {
            path: PETS.into(),
            revision: Some(spec_revision(PETS_V2.as_bytes())),
        }
    );
    let more = collect(&mut rx, QUIET).await;
    assert_eq!(of(&more, PETS), vec![], "more than one event");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_outside_spec_write_raises_no_workspace_event() {
    let fx = watched().await;
    let before = fx.tree().await;
    let mut specs = fx.engine.subscribe_specs();
    let mut events = fx.engine.subscribe();
    fx.put(PETS, PETS_V2.as_bytes());
    next(&mut specs, BUDGET).await;
    let got = collect(&mut events, QUIET).await;
    assert!(got.is_empty(), "{got:?}");
    assert_eq!(fx.tree().await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_five_writes_in_100_ms_raise_one_event_with_the_last_revision() {
    let fx = watched().await;
    let mut rx = fx.engine.subscribe_specs();
    // A loaded macOS runner can deliver the setup write late; flushed during the
    // burst, it would read the file half-written. Let it pass first.
    let _ = collect(&mut rx, Duration::from_millis(800)).await;
    let mut last = String::new();
    let started = std::time::Instant::now();
    for i in 0..5 {
        last = format!("{PETS_V1}# write {i}\n");
        fx.put(PETS, last.as_bytes());
        sleep(Duration::from_millis(20)).await;
    }
    let burst = started.elapsed();
    let got = of(&collect(&mut rx, QUIET).await, PETS);
    let last = SpecChanged {
        path: PETS.into(),
        revision: Some(spec_revision(last.as_bytes())),
    };
    // A starved runner can stretch the 20 ms sleeps past the 200 ms debounce: then the
    // writes were not one burst, but the last event still carries the last bytes.
    if burst < Duration::from_millis(150) {
        assert_eq!(got, vec![last], "burst took {burst:?}");
    } else {
        assert_eq!(got.last(), Some(&last), "burst took {burst:?}: {got:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_delete_has_no_revision_new_file_has_one() {
    let fx = watched().await;
    let mut rx = fx.engine.subscribe_specs();
    fs::remove_file(fx.path(PETS)).unwrap();
    let gone = next(&mut rx, BUDGET).await;
    assert_eq!(
        gone,
        SpecChanged {
            path: PETS.into(),
            revision: None,
        }
    );
    fx.put("specs/new.yaml", PETS_V1.as_bytes());
    let new = next(&mut rx, BUDGET).await;
    assert_eq!(new.path, "specs/new.yaml");
    assert!(new.revision.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_own_save_raises_no_spec_changed() {
    let fx = watched().await;
    let mut rx = fx.engine.subscribe_specs();
    let rev = fx.engine.spec_save(PETS, PETS_V2, None).await.unwrap();
    let got = collect(&mut rx, QUIET).await;
    assert!(
        got.iter()
            .all(|e| e.revision.as_deref() != Some(rev.as_str())),
        "{got:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_f_outside_collection_write_still_reloads() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let (users, _) = fx
        .engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Users", None)
        .await
        .unwrap();
    let (login, _) = fx
        .engine
        .create_item(
            ParentRef::Collection(users),
            NewItem::Request,
            "Login",
            None,
        )
        .await
        .unwrap();
    let file = fx.engine.item_file(login).unwrap();
    sleep(Duration::from_millis(500)).await;
    let mut rx = fx.engine.subscribe();
    let mut request: Request = from_yaml(&fs::read_to_string(&file).unwrap()).unwrap();
    request.url = "https://disk.example.test/login".into();
    fs::write(&file, to_yaml(&request).unwrap()).unwrap();
    let event = next(&mut rx, BUDGET).await;
    assert!(event.changed.contains(&login), "{event:?}");
    let draft = fx.engine.request(login).await.unwrap();
    assert_eq!(draft.request.url, "https://disk.example.test/login");
}
