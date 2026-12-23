//! Tells the page how far a transfer is, without a message for every chunk.

use std::time::{Duration, Instant};

use serde::Serialize;

const INTERVAL: Duration = Duration::from_millis(100);

/// How far a transfer is, in bytes. `total` is `null` when the server gives no length.
#[derive(Clone, Serialize)]
pub struct Progress {
    pub loaded: u64,
    pub total: Option<u64>,
}

/// Sends the first and the last message, and at most one every 100 ms between them.
pub struct Reporter<F> {
    send: F,
    total: Option<u64>,
    last: Option<(Instant, u64)>,
}

impl<F: FnMut(Progress)> Reporter<F> {
    pub fn new(total: Option<u64>, send: F) -> Self {
        Self { send, total, last: None }
    }

    pub fn moved(&mut self, loaded: u64) {
        if self.last.is_none_or(|(sent, _)| sent.elapsed() >= INTERVAL) {
            self.report(loaded);
        }
    }

    pub fn finished(&mut self, loaded: u64) {
        if self.last.is_none_or(|(_, last)| last != loaded) {
            self.report(loaded);
        }
    }

    fn report(&mut self, loaded: u64) {
        self.last = Some((Instant::now(), loaded));
        (self.send)(Progress { loaded, total: self.total });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_small_chunks_give_few_messages() {
        let mut messages = Vec::new();
        let started = Instant::now();
        let mut reporter = Reporter::new(Some(1000), |progress| messages.push(progress.loaded));
        for loaded in 1..=1000 {
            reporter.moved(loaded);
        }
        reporter.finished(1000);
        let most = started.elapsed().as_millis() / INTERVAL.as_millis() + 2;

        assert!(messages.len() as u128 <= most, "{messages:?}");
        assert_eq!((messages.first(), messages.last()), (Some(&1), Some(&1000)));
    }

    #[test]
    fn the_last_message_is_sent_once() {
        let mut messages = Vec::new();
        let mut reporter = Reporter::new(None, |progress| messages.push(progress.loaded));
        reporter.moved(3);
        reporter.finished(3);

        assert_eq!(messages, [3]);
    }
}
