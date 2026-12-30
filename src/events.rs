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
pub const MAX_STREAM_CLIENTS: usize = 8;
pub const CLIENT_QUEUE_FRAMES: usize = 128;
pub const CLIENT_QUEUE_BYTES: usize = 256 * 1024;
pub const MAX_FRAME_BYTES: usize = 16 * 1024;
pub const RETRY_MS: u64 = 3000;
/// Allowlisted stream event names; anything else becomes "message".
pub const EVENT_NAMES: [&str; 10] = [
    "snapshot", "resync", "task", "tool", "provider", "approval", "metrics", "progress", "error",
    "message",
];
// ==================================================================

#[derive(Debug, Clone)]
pub struct Event {
    pub seq: u64,
    pub id: u64,
    pub run_id: String,
    pub kind: String,
    pub data: String,
}

impl Event {
    /// Server-Sent Events wire format (see `src/sse.rs` parser).
    pub fn to_sse(&self) -> String {
        frame(self.seq, &self.kind, &self.data)
    }
}

pub fn heartbeat_sse() -> &'static str {
    ": heartbeat\n\n"
}

#[derive(Default)]
pub struct EventLog {
    runs: HashMap<String, VecDeque<Event>>,
    next_id: HashMap<String, u64>,
    next_seq: u64,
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
        let seq = self.next_seq.max(1);
        self.next_seq = seq + 1;
        let event = Event {
            seq,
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
            self.next_seq = self.next_seq.max(event.seq + 1);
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

    pub fn last_seq(&self) -> u64 {
        self.next_seq.saturating_sub(1)
    }

    /// Retained events after `seq`, or None if pruned (gap).
    pub fn replay_after(&self, seq: u64) -> Option<Vec<Event>> {
        let mut all = self.all();
        all.sort_by_key(|event| event.seq);
        if seq > self.last_seq() {
            return None;
        }
        if let Some(first) = all.first() {
            if seq + 1 < first.seq {
                return None;
            }
        }
        Some(all.into_iter().filter(|event| event.seq > seq).collect())
    }

    pub fn len(&self, run_id: &str) -> usize {
        self.runs.get(run_id).map(|ring| ring.len()).unwrap_or(0)
    }
}

/// One SSE frame: monotonic id, allowlisted name, one-line JSON
/// data (CR/LF encoded, secrets redacted, size capped).
pub fn frame(seq: u64, kind: &str, data: &str) -> String {
    let name = if EVENT_NAMES.contains(&kind) {
        kind
    } else {
        "message"
    };
    let redacted = crate::error::redact(data);
    let capped: String = redacted.chars().take(MAX_FRAME_BYTES / 2).collect();
    let json = crate::json::stringify(&crate::json::Value::Object(vec![
        ("seq".into(), crate::json::Value::Number(seq as f64)),
        ("kind".into(), crate::json::Value::String(name.into())),
        ("data".into(), crate::json::Value::String(capped)),
    ]))
    .unwrap_or_else(|_| "{\"seq\":0}".into());
    format!("id: {seq}\nevent: {name}\ndata: {json}\n\n")
}

pub fn snapshot_frame(seq: u64, resync: bool) -> String {
    frame(seq, if resync { "resync" } else { "snapshot" }, "snapshot")
}

/// Bounded fan-out: publisher never blocks; slow clients are
/// disconnected (queue full) so they can resume/resync.
#[derive(Default)]
pub struct Hub {
    clients: Vec<std::sync::mpsc::SyncSender<String>>,
    last_progress: HashMap<String, u128>,
}

impl Hub {
    pub fn subscribe(&mut self) -> Option<std::sync::mpsc::Receiver<String>> {
        if self.clients.len() >= MAX_STREAM_CLIENTS {
            return None;
        }
        let (sender, receiver) = std::sync::mpsc::sync_channel(CLIENT_QUEUE_FRAMES);
        self.clients.push(sender);
        Some(receiver)
    }

    pub fn client_count(&self) -> usize {
        self.clients.len()
    }

    pub fn close_all(&mut self) {
        self.clients.clear();
    }

    /// Publish one frame. Progress/token deltas coalesce per task
    /// within 100 ms; terminal/error/approval never coalesce.
    pub fn publish(&mut self, event: &Event, now_ms: u128) {
        if matches!(event.kind.as_str(), "progress" | "token") {
            let last = self.last_progress.get(&event.run_id).copied().unwrap_or(0);
            if now_ms.saturating_sub(last) < 100 {
                return;
            }
            self.last_progress.insert(event.run_id.clone(), now_ms);
        }
        let frame = event.to_sse();
        if frame.len() > CLIENT_QUEUE_BYTES {
            return;
        }
        self.clients
            .retain(|client| client.try_send(frame.clone()).is_ok());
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
