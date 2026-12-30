use agentic_loop::persist::{Snapshot, Store};
#[test]
fn persist_roundtrip_redacts_and_corrupt_fails_closed() {
    let dir = std::env::temp_dir().join(format!("agentic-p93-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let store = Store::open(&dir, ".agentic").expect("open");
    let secret = ["sk", "fakesecret1234567890"].join("-");
    store
        .save(&Snapshot {
            state_text: format!("x {secret}"),
            memory: vec!["a".into()],
            rendered_hash: String::new(),
            ..Default::default()
        })
        .expect("save");
    let body = std::fs::read_to_string(store.file()).expect("read");
    assert!(!body.contains(&secret));
    assert_eq!(store.load().expect("load").memory, vec!["a".to_string()]);
    std::fs::write(store.file(), "{bad").expect("corrupt");
    assert!(store.load().is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
