//! Transform worker for tests: the engine runs it with `--sendrook-transform-worker`.

fn main() {
    sendrook_engine::transform::run_worker_if_requested();
}
