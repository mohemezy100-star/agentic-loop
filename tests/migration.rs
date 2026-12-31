//! P08: schema 1 gate-evidence migration backup behavior.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use agentic_loop::doctor::{run as doctor_run, Options};
use agentic_loop::persist::{Snapshot, Store, SCHEMA1_BACKUP_PREFIX};

static N: AtomicUsize = AtomicUsize::new(0);

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "agentic-p08-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

/// Synthetic pre-0.4.0 state: persist version 1 with the flat
/// schema 1 gate-evidence rendering.
fn schema1_body() -> String {
    "{\"version\":1,\"state_text\":\"Next: ship\",\"rendered_hash\":\"\",\
     \"gate_verdict\":\"pass\",\
     \"gate_evidence\":\"asserted_by_host command=cargo test exit_code=0 \
     output_sha256=abc123 git_head=def456 summary=cargo test 42 passed\",\
     \"gate_unix\":1700000000,\"gate_fingerprint\":\"old\",\"memory\":[]}"
        .replace("     ", "")
}

fn write_schema1(dir: &Path) -> PathBuf {
    let agentic = dir.join(".agentic");
    std::fs::create_dir_all(&agentic).expect("agentic");
    let file = agentic.join("state.json");
    std::fs::write(&file, schema1_body()).expect("write schema1");
    file
}

fn backups(dir: &Path) -> Vec<PathBuf> {
    let mut names: Vec<PathBuf> = std::fs::read_dir(dir.join(".agentic"))
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .filter(|path| {
                    path.file_name()
                        .map(|n| n.to_string_lossy().starts_with(SCHEMA1_BACKUP_PREFIX))
                        .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn load_and_doctor_leave_schema1_unchanged_without_backup() {
    let dir = temp_dir();
    std::fs::write(dir.join("STATE.md"), "Next: ship\n").expect("state md");
    let file = write_schema1(&dir);
    let before = std::fs::read(&file).expect("read");
    let store = Store::open(&dir, ".agentic").expect("open");
    let snap = store.load().expect("load");
    // Legacy record is marked unverified in memory, never PASS.
    assert_eq!(snap.gate_verdict, "legacy_unverified");
    assert!(snap.gate_evidence.starts_with("legacy_unverified"));
    assert!(snap.gate_evidence.contains("command=cargo test"));
    let (_, report) = doctor_run(&dir, &Options::default());
    assert!(report.contains("gate_schema=1"), "report: {report}");
    assert!(report.contains("schema1_backup=none"), "report: {report}");
    assert_eq!(std::fs::read(&file).expect("reread"), before);
    assert!(backups(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn first_write_backs_up_exact_bytes_once_second_write_no_new_backup() {
    let dir = temp_dir();
    let file = write_schema1(&dir);
    let original = std::fs::read(&file).expect("read");
    let store = Store::open(&dir, ".agentic").expect("open");
    let mut snap = store.load().expect("load");
    snap.state_text = "Next: migrated".into();
    store.save(&snap).expect("first save");
    let made = backups(&dir);
    assert_eq!(made.len(), 1, "exactly one backup");
    assert_eq!(std::fs::read(&made[0]).expect("backup"), original);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&made[0])
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "backup owner-only");
    }
    // Migrated record stays legacy/unverified, not PASS.
    let loaded = store.load().expect("reload");
    assert_eq!(loaded.gate_verdict, "legacy_unverified");
    // Doctor names the backup file only.
    std::fs::write(dir.join("STATE.md"), "Next: migrated\n").expect("state md");
    let (_, report) = doctor_run(&dir, &Options::default());
    let backup_name = made[0]
        .file_name()
        .expect("name")
        .to_string_lossy()
        .to_string();
    assert!(
        report.contains(&format!("schema1_backup={backup_name}")),
        "report: {report}"
    );
    // Second write creates no additional backup.
    let mut snap = store.load().expect("load2");
    snap.state_text = "Next: again".into();
    store.save(&snap).expect("second save");
    assert_eq!(backups(&dir).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn normal_schema2_write_creates_no_backup() {
    let dir = temp_dir();
    let store = Store::open(&dir, ".agentic").expect("open");
    let snap = Snapshot {
        gate_verdict: "pass".into(),
        gate_evidence: "asserted_by_host evidence=[test: ok [tests/x.rs]] reason= next_action="
            .into(),
        ..Default::default()
    };
    store.save(&snap).expect("save1");
    store.save(&snap).expect("save2");
    assert!(backups(&dir).is_empty());
    assert_eq!(store.load().expect("load").gate_verdict, "pass");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_or_unknown_schema_is_not_overwritten_or_backed_up() {
    for body in ["{bad json", "{\"version\":99,\"gate_evidence\":\"x\"}"] {
        let dir = temp_dir();
        let agentic = dir.join(".agentic");
        std::fs::create_dir_all(&agentic).expect("agentic");
        let file = agentic.join("state.json");
        std::fs::write(&file, body).expect("write");
        let store = Store::open(&dir, ".agentic").expect("open");
        assert!(store.load().is_err());
        assert!(store.save(&Snapshot::default()).is_err());
        assert_eq!(std::fs::read_to_string(&file).expect("read"), body);
        assert!(backups(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(unix)]
#[test]
fn symlinked_state_destination_remains_rejected() {
    let dir = temp_dir();
    let outside = temp_dir();
    let target = outside.join("state.json");
    std::fs::write(&target, schema1_body()).expect("outside");
    let agentic = dir.join(".agentic");
    std::fs::create_dir_all(&agentic).expect("agentic");
    std::os::unix::fs::symlink(&target, agentic.join("state.json")).expect("symlink");
    let store = Store::open(&dir, ".agentic").expect("open");
    assert!(store.save(&Snapshot::default()).is_err());
    assert_eq!(
        std::fs::read_to_string(&target).expect("read"),
        schema1_body()
    );
    assert!(backups(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}
