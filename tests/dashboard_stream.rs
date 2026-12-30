//! Step 87 dashboard live stream: framing, resume, security,
//! backpressure, lifecycle. Offline, no real sockets needed for
//! most checks; one live-server smoke reads real frames.

use agentic_loop::api::Api;
use agentic_loop::events::{frame, heartbeat_sse, Event, EventLog, Hub};
use agentic_loop::server::Request;
use std::path::PathBuf;

const SECRET: &str = "sk-testsecret1234567890";

fn api(tag: &str) -> (Api, PathBuf) {
    let dir = std::env::temp_dir().join(format!("agentic-stream87-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    (Api::new(&dir.join("tasks.json"), &dir), dir)
}

fn request(path: &str, headers: Vec<(&str, &str)>) -> Request {
    Request {
        method: "GET".into(),
        path: path.into(),
        headers: headers
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect(),
        body: String::new(),
    }
}

fn host() -> Vec<(&'static str, &'static str)> {
    vec![("Host", "127.0.0.1:8787")]
}

#[test]
fn exact_framing_heartbeat_injection_and_secret() {
    let framed = frame(43, "task", "line1\r\nid: 999\nevent: error");
    assert!(
        framed.starts_with("id: 43\nevent: task\ndata: {"),
        "{framed}"
    );
    assert_eq!(
        framed.matches("\n\n").count(),
        1,
        "one frame only: {framed}"
    );
    assert!(!framed.contains("\nid: 999"), "{framed}");
    assert_eq!(heartbeat_sse(), ": heartbeat\n\n");
    let secret = frame(1, "message", &format!("key {SECRET}"));
    assert!(!secret.contains(SECRET), "{secret}");
    // Unknown kind falls back to allowlisted message.
    assert!(frame(2, "evil\r\nx", "y").contains("event: message"));
}

#[test]
fn snapshot_then_deltas_and_resume_without_duplicates() {
    let (api, dir) = api("resume");
    api.record_event("run-1", "task", "first");
    api.record_event("run-1", "task", "second");
    let snapshot = api.route(&request("/api/stream", host()));
    assert_eq!(snapshot.status, 200);
    assert_eq!(snapshot.content_type, "text/event-stream; charset=utf-8");
    assert!(
        snapshot.body.starts_with("retry: 3000\n\n"),
        "{}",
        snapshot.body
    );
    assert!(
        snapshot.body.contains("event: snapshot"),
        "{}",
        snapshot.body
    );
    assert!(snapshot
        .headers
        .iter()
        .any(|(n, v)| n == "Cache-Control" && v == "no-store"));
    // Live delta arrives on the stream receiver.
    api.record_event("run-1", "task", "third");
    let receiver = snapshot.stream.expect("stream");
    let delta = receiver
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("delta");
    assert!(delta.contains("third"), "{delta}");
    // Resume after seq 1: replay 2.. without duplicates of 1.
    let mut headers = host();
    headers.push(("Last-Event-ID", "1"));
    let replay = api.route(&request("/api/stream", headers));
    assert!(replay.body.contains("second"), "{}", replay.body);
    assert!(replay.body.contains("third"), "{}", replay.body);
    assert!(!replay.body.contains("first"), "{}", replay.body);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_future_and_pruned_sequence_resync() {
    let (api, dir) = api("resync");
    api.record_event("run-1", "task", "only");
    for last in ["bogus", "9999"] {
        let mut headers = host();
        headers.push(("Last-Event-ID", last));
        let response = api.route(&request("/api/stream", headers));
        assert!(
            response.body.contains("event: resync"),
            "{last}: {}",
            response.body
        );
    }
    // Pruned: retention window moved past the requested sequence.
    let mut log = EventLog::new();
    for i in 0..1005 {
        log.record("run-1", "task", &format!("e{i}"));
    }
    assert!(log.replay_after(1).is_none(), "pruned gap must resync");
    assert!(log.replay_after(log.last_seq()).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sequence_monotonic_across_restart() {
    let (api, dir) = api("restart");
    api.record_event("run-1", "task", "before restart");
    drop(api);
    let api = Api::new(&dir.join("tasks.json"), &dir);
    api.record_event("run-1", "task", "after restart");
    let mut headers = host();
    headers.push(("Last-Event-ID", "0"));
    let replay = api.route(&request("/api/stream", headers));
    let ids: Vec<u64> = replay
        .body
        .lines()
        .filter_map(|line| line.strip_prefix("id: "))
        .filter_map(|value| value.parse().ok())
        .collect();
    assert_eq!(ids, vec![1, 2], "never reused: {}", replay.body);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn auth_host_origin_and_query_token_boundary() {
    let (api, dir) = api("security");
    let api = api.with_auth("admin", "correct horse battery");
    assert_eq!(api.route(&request("/api/stream", host())).status, 401);
    let mut headers = host();
    headers[0] = ("Host", "evil.example.com");
    assert_eq!(api.route(&request("/api/stream", headers)).status, 403);
    let mut headers = host();
    headers.push(("Origin", "https://evil.example.com"));
    assert_eq!(api.route(&request("/api/stream", headers)).status, 403);
    assert_eq!(
        api.route(&request("/api/stream?token=abc", host())).status,
        403
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn slow_client_bounded_disconnected_max_clients_cleanup() {
    let mut hub = Hub::default();
    let slow = hub.subscribe().expect("slow client");
    let event = Event {
        seq: 1,
        id: 1,
        run_id: "run-1".into(),
        kind: "task".into(),
        data: "x".into(),
    };
    for seq in 0..300 {
        let mut event = event.clone();
        event.seq = seq;
        hub.publish(&event, seq as u128 * 1000); // publisher never blocks
    }
    assert_eq!(hub.client_count(), 0, "slow client disconnected");
    drop(slow);
    let mut receivers = Vec::new();
    for _ in 0..8 {
        receivers.push(hub.subscribe().expect("within max"));
    }
    assert!(hub.subscribe().is_none(), "maximum 8 clients");
    drop(receivers);
    hub.publish(&event, 999_999);
    assert_eq!(hub.client_count(), 0, "disconnect cleanup on publish");
}

#[test]
fn frontend_eventsource_fallback_textcontent() {
    let html = agentic_loop::frontend::INDEX_HTML;
    assert!(html.contains("new EventSource(\"/api/stream\")"));
    assert!(html.contains("startPolling"));
    assert!(html.contains("textContent"));
    assert!(!html.contains("innerHTML"));
    assert!(html.contains("pagehide"));
    assert!(html.contains("reconnecting"));
}
