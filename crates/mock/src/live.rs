//! Live state of a running mock: knobs, random draws and the traffic log.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use sendrook_model::{Id, MOCK_TRAFFIC_LIMIT, MockDef, MockEvent, MockHit, MockInfo, MockKnobs};
use tokio::sync::broadcast;

use sendrook_engine::console_redact::is_secret_param;
use sendrook_engine::{Engine, EngineError};

use super::{MockState, Mocks, Running, check_knobs, lock};

/// Knobs, random source and traffic of one running mock.
pub(crate) struct Live {
    knobs: RwLock<MockKnobs>,
    /// Seeded once at start; knob changes and reloads keep its sequence.
    rng: Mutex<fastrand::Rng>,
    traffic: Mutex<Traffic>,
}

#[derive(Default)]
struct Traffic {
    /// The last `MOCK_TRAFFIC_LIMIT` hits, oldest first.
    ring: VecDeque<MockHit>,
    /// The last `seq` given.
    seq: u64,
    /// Set by the stop before it sends `Changed {running: false}`.
    closed: bool,
}

impl Live {
    pub(crate) fn new(def: &MockDef) -> Live {
        Live {
            knobs: RwLock::new(def.knobs.clone()),
            rng: Mutex::new(
                def.seed
                    .map_or_else(fastrand::Rng::new, fastrand::Rng::with_seed),
            ),
            traffic: Mutex::default(),
        }
    }

    pub(crate) fn knobs(&self) -> MockKnobs {
        self.knobs
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn set_knobs(&self, knobs: MockKnobs) {
        *self.knobs.write().unwrap_or_else(PoisonError::into_inner) = knobs;
    }

    /// A number in `[0, 1)` deciding error injection.
    pub(crate) fn draw(&self) -> f64 {
        lock(&self.rng).f64()
    }

    /// Logs `hit` of mock `mock` with its `seq`, time and masked query, and sends it on
    /// `events`; `false`, logging nothing, once the mock is stopped.
    pub(crate) fn record(
        &self,
        mock: Id,
        events: &broadcast::Sender<MockEvent>,
        mut hit: MockHit,
    ) -> bool {
        hit.mock = mock;
        hit.at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        hit.path = mask_query(&hit.path);
        // Sending under the lock keeps `Traffic` events in `seq` order, and before the
        // stop's `Changed`.
        let mut traffic = lock(&self.traffic);
        if traffic.closed {
            return false;
        }
        traffic.seq += 1;
        hit.seq = traffic.seq;
        if traffic.ring.len() == MOCK_TRAFFIC_LIMIT {
            traffic.ring.pop_front();
        }
        traffic.ring.push_back(hit.clone());
        let _ = events.send(MockEvent::Traffic { hit });
        true
    }

    /// Ends the traffic: later hits are not logged or sent.
    pub(crate) fn close(&self) {
        lock(&self.traffic).closed = true;
    }

    pub(crate) fn traffic(&self) -> Vec<MockHit> {
        lock(&self.traffic).ring.iter().cloned().collect()
    }
}

/// `target` with the value of every query parameter named in `sensitive::QUERY` (any
/// case, percent-decoded) replaced by `***`.
fn mask_query(target: &str) -> String {
    let Some((path, query)) = target.split_once('?') else {
        return target.to_owned();
    };
    let pairs: Vec<String> = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, _)) if is_secret_param(key) => {
                format!("{key}=***")
            }
            _ => pair.to_owned(),
        })
        .collect();
    format!("{path}?{}", pairs.join("&"))
}

/// Sends `MockEvent::Changed` for `info`.
pub(crate) fn changed(state: &MockState, info: MockInfo) {
    let _ = state.events.send(MockEvent::Changed { info });
}

/// Sends `Changed` for `running` if it still runs. Under the `running` lock: a stop
/// removes the mock under it before sending `running: false`.
pub(crate) fn changed_while_running(state: &MockState, running: &Arc<Running>) {
    let all = lock(&state.running);
    if all.iter().any(|r| Arc::ptr_eq(r, running)) {
        changed(state, running.info());
    }
}

impl Mocks {
    /// Sets the knobs of mock `id` without a restart: the running mock answers its next
    /// request with them, and a saved mock of that id keeps them.
    pub async fn mock_update(
        &self,
        engine: &Engine,
        id: Id,
        knobs: MockKnobs,
    ) -> Result<MockInfo, EngineError> {
        check_knobs(&knobs)?;
        let running = lock(&self.state.running)
            .iter()
            .find(|r| r.def.id == id)
            .cloned();
        if let Some(running) = &running {
            running.live.set_knobs(knobs.clone());
        }
        let saved = if super::saved::save_mock_knobs(engine, id, knobs.clone())? {
            Some(
                self.mock_servers(engine)
                    .into_iter()
                    .find(|m| m.id == id)
                    .map(|m| MockInfo {
                        id: m.id,
                        name: m.name,
                        source: m.source,
                        port: m.port,
                        url: format!("http://127.0.0.1:{}", m.port),
                        running: false,
                        knobs: m.knobs,
                        operations: 0,
                        examples: 0,
                        error: None,
                        warnings: Vec::new(),
                    })
                    .ok_or(EngineError::MockNotFound { id })?,
            )
        } else {
            None
        };
        // Decided and sent under the lock: a mock stopped meanwhile never shows as
        // running after its stop's `Changed`.
        let all = lock(&self.state.running);
        let info = match (all.iter().find(|r| r.def.id == id), saved, running) {
            (Some(now), ..) => {
                // A restart during the save started with the old knobs.
                now.live.set_knobs(knobs);
                now.info()
            }
            (None, Some(saved), _) => saved,
            (None, None, Some(stopped)) => stopped.stopped(),
            (None, None, None) => return Err(EngineError::MockNotFound { id }),
        };
        changed(&self.state, info.clone());
        Ok(info)
    }

    /// Traffic log of running mock `id`, oldest first.
    pub fn mock_traffic(&self, _engine: &Engine, id: Id) -> Result<Vec<MockHit>, EngineError> {
        lock(&self.state.running)
            .iter()
            .find(|r| r.def.id == id)
            .map(|r| r.live.traffic())
            .ok_or(EngineError::MockNotFound { id })
    }

    /// Traffic and changes of every mock of this engine.
    pub fn subscribe_mocks(&self) -> broadcast::Receiver<MockEvent> {
        self.state.events.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::mask_query;

    // The name is percent-decoded before the sensitive check.
    #[test]
    fn percent_encoded_sensitive_names_are_masked() {
        assert_eq!(
            mask_query("/leak?token=abc&api%5Fkey=S1&Access%5FToken=S2&page=2"),
            "/leak?token=***&api%5Fkey=***&Access%5FToken=***&page=2"
        );
    }
}
