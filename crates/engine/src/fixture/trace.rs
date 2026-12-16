//! Log capture for tests: one global `tracing` subscriber per test binary that writes
//! every field of every span and event into one buffer. Tests look for their own
//! values after a [`mark`], so tests running in parallel do not mix.

use std::fmt::Write as _;
use std::sync::{Mutex, Once, PoisonError};

/// Everything every span and event of this binary recorded.
static TRACED: Mutex<String> = Mutex::new(String::new());

struct Fields<'a>(&'a mut String);

impl tracing::field::Visit for Fields<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        let _ = write!(self.0, " {}={value:?}", field.name());
    }
}

fn traced() -> std::sync::MutexGuard<'static, String> {
    TRACED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A global subscriber writing every field into `TRACED`.
struct Capture;

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        span.record(&mut Fields(&mut traced()));
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, values: &tracing::span::Record<'_>) {
        values.record(&mut Fields(&mut traced()));
    }

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        event.record(&mut Fields(&mut traced()));
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// Installs the capture once for the binary; the length of the log now.
pub fn mark() -> usize {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| tracing::subscriber::set_global_default(Capture).unwrap());
    traced().len()
}

/// What was logged since `mark` (from [`mark`]).
pub fn since(mark: usize) -> String {
    traced().get(mark..).unwrap_or_default().to_owned()
}
