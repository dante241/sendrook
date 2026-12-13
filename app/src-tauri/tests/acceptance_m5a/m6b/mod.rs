//! Automation acceptance of the app through IPC on `MockRuntime` as the webview does it:
//! the LoadTest window and its capability, load commands and their events, saved load
//! tests and monitors with `settings://changed`, run history, the scheduler and its
//! alerts, the Request menu entry and the regenerated bindings. Fixture: the
//! self-contained server of `server.rs` and the `ops-api` builder of `support.rs`.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m6b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.d | `monitors::ac01_d_bindings_have_the_new_types_and_commands` |
//! | AC-02.e, f | `load::ac02_*` |
//! | AC-05.b | `monitors::ac05_b_monitor_commands_notify_every_window_once_and_reload` |
//! | AC-05.f | `load::ac05_f_load_test_save_and_delete_notify_every_window_once` |
//! | AC-07.a–e | `windows::ac07_*` |
//! | AC-08.e | `windows::ac08_e_request_menu_has_load_test` |
//! | AC-09.a–f | `load::ac09_*` |
//! | AC-10.a–e | `load::ac10_*` |
//! | AC-14.a–e | `scheduler::ac14_*` (AC-14.f by hand) |
//! | AC-15.a–e | `scheduler::ac15_*` (AC-15.f by hand) |
//! | AC-16.a | `monitors::ac16_a_*`, `scheduler::ac16_a_monitor_list_shows_the_last_run` |
//! | AC-16.b, c, e | `monitors::ac16_*` |
//! | AC-16.d | `windows::ac16_d_show_run_opens_the_loadtest_window_of_the_monitors_root` |
//!
//! `scheduler.rs` drives `sendrook_app::monitors::Scheduler`. The monitor and run
//! history commands are granted to LoadTest windows only, so the suite calls them from
//! `OpsFx::lt()` (D59).

mod load;
mod monitors;
mod scheduler;
mod server;
mod support;
mod windows;
