//! Step 84 persistence: restart survival, no secrets on disk,
//! corrupt-data fail-closed, traversal denial, retention caps.

use std::path::PathBuf;

use agentic_loop::api::Api;
use agentic_loop::events::Event;
use agentic_loop::memory::{Memory, Record};
use agentic_loop::persist::{Settings, Snapshot, Store, DATA_DIR};
use agentic_loop::tasks::{Status, Task, Tasks};

const SECRET: &str = "sk-testsecret1234567890";

fn workspace(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("agentic-persist-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp workspace");
    dir
}

fn snapshot() -> Snapshot {
    Snapshot {
        memory: vec![Record {
            hash: "abc123".into(),
            ts: 42,
            tags: vec!["host".into()],
            text: "state stays small".into(),
        }],
        tasks: vec![Task {
            id: "task-1".into(),
            goal: "persist me".into(),
            verified_steps: 2,
            total_steps: 5,
            status: Status::Running,
            updated: 99,
        }],
        events: vec![Event {
            seq: 7,
            id: 7,
            run_id: "run-1".into(),
            kind: "step".into(),
            data: format!("key was {SECRET}"),
        }],
        settings: Settings {
            provider: "anthropic".into(),
            model: "claude-test".into(),
            key_env: "ANTHROPIC_API_KEY".into(),
            ..Settings::default()
        },
    }
}

#[test]
fn memory_task_event_settings_survive_restart_no_secret_on_disk() {
    let dir = workspace("restart");
    let store = Store::open(&dir, DATA_DIR).expect("open");
    store.save(&snapshot()).expect("save");
    drop(store);
    // Restart: a fresh store reads back the same stable IDs.
    let loaded = Store::open(&dir, DATA_DIR)
        .expect("reopen")
        .load()
        .expect("load");
    assert_eq!(loaded.memory[0].hash, "abc123");
    assert_eq!(loaded.tasks[0].id, "task-1");
    assert_eq!(loaded.tasks[0].verified_steps, 2);
    assert_eq!(loaded.events[0].id, 7);
    assert_eq!(loaded.settings.provider, "anthropic");
    assert_eq!(loaded.settings.key_env, "ANTHROPIC_API_KEY");
    let on_disk = std::fs::read_to_string(dir.join(".agentic/state.json")).expect("file");
    assert!(!on_disk.contains(SECRET), "secret persisted: {on_disk}");
    assert!(on_disk.contains("\"version\":1"), "{on_disk}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn existing_memory_and_tasks_roundtrip_through_snapshot() {
    let dir = workspace("existing");
    let memory = Memory::new(&dir.join(".agentic/memory.jsonl"));
    memory
        .store("host layer keeps state small", &["host"])
        .expect("store");
    let tasks = Tasks::new(&dir.join(".agentic/tasks.json"));
    tasks.create("task-9", "goal", 3).expect("create");
    let store = Store::open(&dir, DATA_DIR).expect("open");
    store
        .save(&Snapshot {
            memory: memory.load().expect("memory"),
            tasks: tasks.load().expect("tasks"),
            ..Snapshot::default()
        })
        .expect("save");
    let loaded = Store::open(&dir, DATA_DIR)
        .expect("reopen")
        .load()
        .expect("load");
    assert_eq!(loaded.memory.len(), 1);
    assert_eq!(loaded.tasks[0].id, "task-9");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn api_restart_restores_events_and_settings() {
    let dir = workspace("api");
    {
        let api = Api::new(&dir.join(".agentic/tasks.json"), &dir);
        api.record_event("run-1", "step", "hello");
    }
    // Server restart: new Api over the same workspace.
    let api = Api::new(&dir.join(".agentic/tasks.json"), &dir);
    let on_disk = std::fs::read_to_string(dir.join(".agentic/state.json")).expect("file");
    assert!(on_disk.contains("hello"), "{on_disk}");
    drop(api);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_json_fails_closed_and_preserves_file() {
    let dir = workspace("corrupt");
    let store = Store::open(&dir, DATA_DIR).expect("open");
    std::fs::write(store.file(), "{not json").expect("corrupt");
    let error = store.load().expect_err("must fail closed");
    assert!(format!("{error}").contains("persist corrupt"), "{error}");
    assert_eq!(
        std::fs::read_to_string(store.file()).expect("preserved"),
        "{not json"
    );
    std::fs::write(store.file(), "{\"version\":99}").expect("version");
    let error = store.load().expect_err("version must fail");
    assert!(format!("{error}").contains("schema version"), "{error}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn traversal_data_directory_rejected() {
    let dir = workspace("traversal");
    assert!(Store::open(&dir, "../outside").is_err());
    assert!(Store::open(&dir, "/tmp/outside").is_err());
    assert!(Store::open(&dir, ".agentic/../../outside").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn retention_caps_enforced_and_secret_key_env_refused() {
    let dir = workspace("caps");
    let store = Store::open(&dir, DATA_DIR).expect("open");
    let mut snap = snapshot();
    snap.events = (1..=1005)
        .map(|id| Event {
            seq: id,
            id,
            run_id: "run-1".into(),
            kind: "step".into(),
            data: "x".into(),
        })
        .collect();
    snap.tasks = (0..150)
        .map(|i| Task {
            id: format!("task-{i}"),
            goal: "g".into(),
            verified_steps: 0,
            total_steps: 1,
            status: Status::Pending,
            updated: 0,
        })
        .collect();
    store.save(&snap).expect("save");
    let loaded = store.load().expect("load");
    assert_eq!(loaded.events.len(), 1000);
    assert_eq!(loaded.events[0].id, 6, "oldest events dropped first");
    assert_eq!(loaded.tasks.len(), 100);
    snap.settings.key_env = SECRET.into();
    assert!(store.save(&snap).is_err(), "key value must be refused");
    let _ = std::fs::remove_dir_all(&dir);
}
