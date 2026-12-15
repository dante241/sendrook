//! Live state of a running mock: knobs, random draws and the traffic log.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use sendrook_model::{Id, MOCK_TRAFFIC_LIMIT, MockDef, MockEvent, MockHit, MockInfo, MockKnobs};
use tokio::sync::broadcast;

use super::{MockState, check_knobs, lock};
use crate::sensitive::QUERY;
use crate::{Engine, EngineError};

/// Knobs, random source and traffic of one running mock.
pub(crate) struct Live {
    knobs: RwLock<MockKnobs>,
    /// Seeded once at start; knob changes and reloads keep its sequence.
    rng: Mutex<fastrand::Rng>,
    /// The last `MOCK_TRAFFIC_LIMIT` hits, oldest first, and the last `seq` given.
    traffic: Mutex<(VecDeque<MockHit>, u64)>,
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
    /// `events`.
    pub(crate) fn record(&self, mock: Id, events: &broadcast::Sender<MockEvent>, mut hit: MockHit) {
        hit.mock = mock;
        hit.at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        hit.path = mask_query(&hit.path);
        // Sending under the lock keeps `Traffic` events in `seq` order.
        let mut traffic = lock(&self.traffic);
        let (ring, seq) = &mut *traffic;
        *seq += 1;
        hit.seq = *seq;
        if ring.len() == MOCK_TRAFFIC_LIMIT {
            ring.pop_front();
        }
        ring.push_back(hit.clone());
        let _ = events.send(MockEvent::Traffic { hit });
    }

    pub(crate) fn traffic(&self) -> Vec<MockHit> {
        lock(&self.traffic).0.iter().cloned().collect()
    }
}

/// `target` with the value of every query parameter named in `sensitive::QUERY` (any
/// case) replaced by `***`.
fn mask_query(target: &str) -> String {
    let Some((path, query)) = target.split_once('?') else {
        return target.to_owned();
    };
    let pairs: Vec<String> = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, _)) if QUERY.iter().any(|q| key.eq_ignore_ascii_case(q)) => {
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

impl Engine {
    /// Sets the knobs of mock `id` without a restart: the running mock answers its next
    /// request with them, and a saved mock of that id keeps them.
    pub async fn mock_update(&self, id: Id, knobs: MockKnobs) -> Result<MockInfo, EngineError> {
        check_knobs(&knobs)?;
        let running = lock(&self.mocks.running)
            .iter()
            .find(|r| r.def.id == id)
            .cloned();
        if let Some(running) = &running {
            running.live.set_knobs(knobs.clone());
        }
        let saved = self.save_mock_knobs(id, knobs)?;
        let info = match running {
            Some(running) => running.info(),
            None if saved => self
                .mock_servers()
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
            None => return Err(EngineError::MockNotFound { id }),
        };
        changed(&self.mocks, info.clone());
        Ok(info)
    }

    /// Traffic log of running mock `id`, oldest first.
    pub fn mock_traffic(&self, id: Id) -> Result<Vec<MockHit>, EngineError> {
        lock(&self.mocks.running)
            .iter()
            .find(|r| r.def.id == id)
            .map(|r| r.live.traffic())
            .ok_or(EngineError::MockNotFound { id })
    }

    /// Traffic and changes of every mock of this engine.
    pub fn subscribe_mocks(&self) -> broadcast::Receiver<MockEvent> {
        self.mocks.events.subscribe()
    }
}
