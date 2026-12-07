//! R7 state dir: the XDG split layout — profiles under the
//! data root, the disclosure log under the state root — and
//! the one-time, hash-verified migration of a pre-split log.
//! `v_` validation, `a_` adversarial.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use mesmer::store::{DisclosureEvent, DisclosureRecord, Store};
use serde_json::{Value, json};

static SEQ: AtomicU64 = AtomicU64::new(0);
const T0: i64 = 1_790_000_000;

const LINE_A: &str =
    "{\"at_unix_s\":1790000000,\"event\":\"profile_created\",\"profile_id\":\"p1\",\"detail\":{}}";
const LINE_B: &str = "{\"at_unix_s\":1790000100,\"event\":\"delivery_disclosed\",\"profile_id\":\"p1\",\"detail\":{}}";
const LINE_C: &str =
    "{\"at_unix_s\":1790000200,\"event\":\"session_opened\",\"profile_id\":\"p1\",\"detail\":{}}";

/// A scratch pair of roots (removed on drop).
struct Roots {
    base: PathBuf,
    data: PathBuf,
    state: PathBuf,
}

impl Drop for Roots {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn roots(tag: &str) -> Roots {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("mesmer-split-{tag}-{}-{n}", std::process::id()));
    let data = base.join("data");
    let state = base.join("state");
    Roots { base, data, state }
}

fn jsonl(lines: &[&str]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for line in lines {
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
    }
    bytes
}

fn seed_log(dir: &Path, lines: &[&str]) -> Vec<u8> {
    std::fs::create_dir_all(dir).unwrap();
    let bytes = jsonl(lines);
    std::fs::write(dir.join("disclosure.jsonl"), &bytes).unwrap();
    bytes
}

fn migration_records(state: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(state.join("migrations.jsonl")).unwrap();
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn delivery_record() -> DisclosureRecord<'static> {
    DisclosureRecord {
        at_unix_s: T0,
        event: DisclosureEvent::DeliveryDisclosed,
        profile_id: "p1",
        detail: json!({}),
    }
}

#[test]
fn v_split_layout_profiles_in_data_log_in_state() {
    let roots = roots("layout");
    let store = Store::open_split(&roots.data, &roots.state).unwrap();
    assert_eq!(store.root(), roots.data.as_path());
    assert_eq!(store.state_root(), roots.state.as_path());
    assert_eq!(
        store.disclosure_path(),
        roots.state.join("disclosure.jsonl")
    );
    assert!(roots.data.join("profiles").is_dir());
    store.append_disclosure(&delivery_record()).unwrap();
    let logged = std::fs::read_to_string(roots.state.join("disclosure.jsonl")).unwrap();
    assert!(logged.contains("\"delivery_disclosed\""));
    assert!(!roots.data.join("disclosure.jsonl").exists());
    // The cadence read comes from the state copy.
    assert_eq!(store.deliveries_between("p1", T0, T0 + 1).unwrap(), 1);
}

#[test]
fn v_migration_moves_a_pre_split_log_byte_identically() {
    let roots = roots("move");
    let seeded = seed_log(&roots.data, &[LINE_A, LINE_B, LINE_C]);
    let store = Store::open_split(&roots.data, &roots.state).unwrap();
    assert!(!roots.data.join("disclosure.jsonl").exists());
    assert_eq!(
        std::fs::read(roots.state.join("disclosure.jsonl")).unwrap(),
        seeded
    );
    let records = migration_records(&roots.state);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["kind"], "disclosure_log_moved");
    assert_eq!(records[0]["bytes"], seeded.len() as u64);
    assert_eq!(records[0]["sha256_before"], records[0]["sha256_after"]);
    assert!(
        records[0]["from"]
            .as_str()
            .unwrap()
            .ends_with("data/disclosure.jsonl")
    );
    assert!(
        records[0]["to"]
            .as_str()
            .unwrap()
            .ends_with("state/disclosure.jsonl")
    );
    // The moved log is the live one: appends land in state.
    store.append_disclosure(&delivery_record()).unwrap();
    assert_eq!(store.deliveries_between("p1", T0, T0 + 1).unwrap(), 1);
}

#[test]
fn v_migration_is_idempotent() {
    let roots = roots("idem");
    let seeded = seed_log(&roots.data, &[LINE_A]);
    drop(Store::open_split(&roots.data, &roots.state).unwrap());
    drop(Store::open_split(&roots.data, &roots.state).unwrap());
    assert_eq!(
        std::fs::read(roots.state.join("disclosure.jsonl")).unwrap(),
        seeded
    );
    assert_eq!(migration_records(&roots.state).len(), 1);
}

#[test]
fn a_interrupted_copy_dedupes_identical_logs() {
    let roots = roots("dedupe");
    let seeded = seed_log(&roots.data, &[LINE_A, LINE_B]);
    let state_seeded = seed_log(&roots.state, &[LINE_A, LINE_B]);
    assert_eq!(seeded, state_seeded);
    Store::open_split(&roots.data, &roots.state).unwrap();
    assert!(!roots.data.join("disclosure.jsonl").exists());
    assert_eq!(
        std::fs::read(roots.state.join("disclosure.jsonl")).unwrap(),
        seeded
    );
    let records = migration_records(&roots.state);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["kind"], "disclosure_log_deduped");
}

#[test]
fn a_legacy_writes_after_migration_merge_without_loss() {
    let roots = roots("merge");
    let state_seeded = seed_log(&roots.state, &[LINE_A]);
    let legacy = seed_log(&roots.data, &[LINE_B, LINE_C]);
    Store::open_split(&roots.data, &roots.state).unwrap();
    assert!(!roots.data.join("disclosure.jsonl").exists());
    let mut expected = state_seeded.clone();
    expected.extend_from_slice(&legacy);
    assert_eq!(
        std::fs::read(roots.state.join("disclosure.jsonl")).unwrap(),
        expected
    );
    let records = migration_records(&roots.state);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["kind"], "disclosure_log_merged");
    assert_eq!(records[0]["bytes"], legacy.len() as u64);
}

#[test]
fn a_single_root_open_keeps_the_legacy_layout() {
    let roots = roots("legacy");
    let seeded = seed_log(&roots.data, &[LINE_A]);
    let store = Store::open(&roots.data).unwrap();
    assert_eq!(store.disclosure_path(), roots.data.join("disclosure.jsonl"));
    assert_eq!(
        std::fs::read(roots.data.join("disclosure.jsonl")).unwrap(),
        seeded
    );
    assert!(!roots.data.join("migrations.jsonl").exists());
    store.append_disclosure(&delivery_record()).unwrap();
    assert_eq!(store.deliveries_between("p1", T0, T0 + 1).unwrap(), 1);
}
