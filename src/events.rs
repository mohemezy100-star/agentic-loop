//! Run events with replay from a bounded ring buffer.
//!
//! Each run keeps at most [`MAX_EVENTS_PER_RUN`] events with
//! monotonic ids. A reconnecting client sends its last seen id and
//! replays everything after it — reconnecting after event 42
//! replays event 43 onward. Heartbeats keep idle streams alive.

use std::collections::{HashMap, VecDeque};

// ============================ SETTINGS ============================
pub const MAX_EVENTS_PER_RUN: usize = 1000;
pub const HEARTBEAT_SECS: u64 = 15;
// ==================================================================

#[derive(Debug, Clone)]
pub struct Event {
    pub id: u64,
    pub run_id: String,
    pub kind: String,
    pub data: String,
}

impl Event {
    /// Server-Sent Events wire format (see `src/sse.rs` parser).
    pub fn to_sse(&self) -> String {
        let data = self.data.replace('\n', "\ndata: ");
        format!("id: {}\nevent: {}\ndata: {}\n\n", self.id, self.kind, data)
    }
}

pub fn heartbeat_sse() -> &'static str {
    ": heartbeat\n\n"
}

#[derive(Default)]
pub struct EventLog {
    runs: HashMap<String, VecDeque<Event>>,
    next_id: HashMap<String, u64>,
}

impl EventLog {
    pub fn new() -> EventLog {
        EventLog::default()
    }

    pub fn record(&mut self, run_id: &str, kind: &str, data: &str) -> Event {
        let id = {
            let next = self.next_id.entry(run_id.to_string()).or_insert(1);
            let id = *next;
            *next += 1;
            id
        };
        let event = Event {
            id,
            run_id: run_id.to_string(),
            kind: kind.to_string(),
            data: crate::error::redact(data),
        };
        let ring = self.runs.entry(run_id.to_string()).or_default();
        ring.push_back(event.clone());
        while ring.len() > MAX_EVENTS_PER_RUN {
            ring.pop_front();
        }
        event
    }

    /// Events after `after_id`, oldest first — the replay window.
    pub fn replay(&self, run_id: &str, after_id: u64) -> Vec<Event> {
        self.runs
            .get(run_id)
            .map(|ring| {
                ring.iter()
                    .filter(|event| event.id > after_id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn replay_sse(&self, run_id: &str, after_id: u64) -> String {
        let mut out = String::new();
        for event in self.replay(run_id, after_id) {
            out.push_str(&event.to_sse());
        }
        out.push_str(heartbeat_sse());
        out
    }

    /// Restore persisted events, keeping IDs and the next-ID counter.
    pub fn restore(&mut self, events: &[Event]) {
        for event in events {
            let next = self.next_id.entry(event.run_id.clone()).or_insert(1);
            *next = (*next).max(event.id + 1);
            let ring = self.runs.entry(event.run_id.clone()).or_default();
            ring.push_back(event.clone());
            while ring.len() > MAX_EVENTS_PER_RUN {
                ring.pop_front();
            }
        }
    }

    /// All retained events, run by run, oldest first.
    pub fn all(&self) -> Vec<Event> {
        let mut runs: Vec<&String> = self.runs.keys().collect();
        runs.sort();
        runs.iter()
            .flat_map(|run| self.runs[*run].iter().cloned())
            .collect()
    }

    pub fn len(&self, run_id: &str) -> usize {
        self.runs.get(run_id).map(|ring| ring.len()).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnect_replays_after_last_seen() {
        let mut log = EventLog::new();
        for i in 1..=50 {
            log.record("run-1", "step", &format!("step {i}"));
        }
        let replay = log.replay("run-1", 42);
        assert_eq!(replay.first().map(|e| e.id), Some(43));
        assert_eq!(replay.len(), 8);
        let sse = log.replay_sse("run-1", 42);
        assert!(sse.contains("id: 43"));
        assert!(sse.contains(": heartbeat"));
    }

    #[test]
    fn ring_buffer_is_bounded() {
        let mut log = EventLog::new();
        for i in 0..(MAX_EVENTS_PER_RUN + 25) {
            log.record("run-1", "tick", &i.to_string());
        }
        assert_eq!(log.len("run-1"), MAX_EVENTS_PER_RUN);
        assert_eq!(HEARTBEAT_SECS, 15);
    }
}
