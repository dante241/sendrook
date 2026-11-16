#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> anyhow::Result<()> {
    // The same executable serves as the jq worker of response filters.
    sendrook_engine::transform::run_worker_if_requested();
    sendrook_app::run()
}
