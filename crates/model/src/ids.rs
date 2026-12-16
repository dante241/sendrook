use std::sync::{Mutex, PoisonError};

use crate::Id;

/// Hands out ids larger than every id it returned before, even within one
/// millisecond: ids made in order sort in that order.
#[derive(Debug, Default)]
pub struct MonotonicIds(Mutex<ulid::Generator>);

impl MonotonicIds {
    pub fn next(&self) -> Id {
        let mut generator = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Id(generator
            .generate()
            .unwrap_or_else(ulid::Overflow::commit_overflow_increment))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monotonic_ids_strictly_increase() {
        let ids = MonotonicIds::default();
        let mut last = ids.next();
        for _ in 0..1000 {
            let next = ids.next();
            assert!(last < next);
            last = next;
        }
    }
}
