//! `monitor_*` and `run_history_*` commands over IPC, and the app's monitor scheduler
//! (`AppState.monitors`) driven by `fire_due(app, now)` with synthetic times and a
//! recording `Notifier`.
//!
//! Clause map: AC-14.a–e, AC-15.a–e → `scheduler`; AC-05.b, AC-16.a–e → `commands`;
//! AC-15.b with no window and AC-16.d creating the LoadTest window → `fresh`. AC-14.f and
//! AC-15.f (real sleep/wake, real OS notification) are checked by hand; MockRuntime
//! sends no focus events, so "the window focused last" of AC-15.b is checked by hand.
//! Fixture (workspace `mon-api`, LoadTest window, recording notifier) → `fixture`.

mod alert;
mod commands;
mod fixture;
mod fresh;
mod scheduler;
