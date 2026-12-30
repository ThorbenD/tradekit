// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! Markets a venue says it does not list, left unasked for a while. One such answer is
//! only a doubt: exchanges answer a passing fault the same way now and then (Hyperliquid's
//! 500 with `null`), and dropping a venue on it would move every average it is part of.
//! A second in a row confirms it; any answer with a figure clears it.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Mutex;
use std::time::{Duration, Instant};

enum State {
    Doubted,
    Since(Instant),
}

pub struct Unlisted<K> {
    state: Mutex<HashMap<K, State>>,
    left_for: Duration,
}

impl<K: Eq + Hash> Unlisted<K> {
    pub fn new(left_for: Duration) -> Self {
        Self { state: Mutex::new(HashMap::new()), left_for }
    }

    /// Whether `key` is confirmed unlisted and not to be asked yet.
    pub fn skipped(&self, key: &K) -> bool {
        self.skipped_at(key, Instant::now())
    }

    /// The venue said it does not list `key`.
    pub fn refused(&self, key: K) {
        self.refused_at(key, Instant::now());
    }

    /// The venue answered `key` with a figure.
    pub fn answered(&self, key: &K) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).remove(key);
    }

    fn skipped_at(&self, key: &K, now: Instant) -> bool {
        matches!(self.state.lock().unwrap_or_else(|e| e.into_inner()).get(key), Some(State::Since(at)) if now.duration_since(*at) < self.left_for)
    }

    fn refused_at(&self, key: K, now: Instant) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        // Doubted once already, or confirmed before: confirmed from now.
        let next = if state.contains_key(&key) { State::Since(now) } else { State::Doubted };
        state.insert(key, next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_refusal_is_a_doubt_two_in_a_row_leave_the_market_out() {
        let u = Unlisted::new(Duration::from_secs(3600));
        let t = Instant::now();
        u.refused_at("XAU", t);
        assert!(!u.skipped_at(&"XAU", t), "one answer drops nothing");
        u.refused_at("XAU", t);
        assert!(u.skipped_at(&"XAU", t + Duration::from_secs(60)));
        assert!(!u.skipped_at(&"XAU", t + Duration::from_secs(3600)), "asked again after the hour");
        // Still refused when asked again: left out at once, no second doubt.
        u.refused_at("XAU", t + Duration::from_secs(3600));
        assert!(u.skipped_at(&"XAU", t + Duration::from_secs(3601)));
    }

    #[test]
    fn an_answer_between_two_refusals_clears_the_doubt() {
        let u = Unlisted::new(Duration::from_secs(3600));
        let t = Instant::now();
        u.refused_at("BTC", t);
        u.answered(&"BTC");
        u.refused_at("BTC", t);
        assert!(!u.skipped_at(&"BTC", t), "a passing fault between figures keeps the venue in");
    }
}
