//! Ids handed out through one `EngineShared`: undo handles stay unique across the
//! sessions that share it, and its id source only ever grows.

use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{Id, ParentRef};

use super::{new_request, users_auth};

#[tokio::test]
async fn ac04_c_two_sessions_of_one_shared_get_distinct_undo_ids() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let shared =
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap();
    let first = Engine::with_shared(shared.clone());
    let second = Engine::with_shared(shared);

    let (users_one, _) = users_auth(&first, one.path()).await;
    let (users_two, _) = users_auth(&second, two.path()).await;
    let req_one = new_request(&first, ParentRef::Collection(users_one), "One").await;
    let req_two = new_request(&second, ParentRef::Collection(users_two), "Two").await;

    let undo_one = first.delete_items(&[req_one]).await.unwrap().undo;
    let undo_two = second.delete_items(&[req_two]).await.unwrap().undo;

    assert_ne!(undo_one, undo_two);
}

#[test]
fn engine_shared_ids_next_strictly_increases() {
    let engine = Engine::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap();
    let seq: Vec<Id> = (0..100).map(|_| engine.shared().ids().next()).collect();
    for pair in seq.windows(2) {
        assert!(
            pair[0] < pair[1],
            "ids not strictly increasing: {:?} then {:?}",
            pair[0],
            pair[1]
        );
    }
}
