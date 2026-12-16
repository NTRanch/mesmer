//! Persistence: consent profiles as JSON files under the data
//! directory (`MESMER_DATA_DIR`) and the disclosure seam under
//! the state directory (`MESMER_STATE_DIR`).
//!
//! Layout: `<data>/profiles/<profile_id>.json` and the append-only
//! `<state>/disclosure.jsonl`. The roots coincide in the legacy
//! single-directory layout ([`Store::open`]); the split layout
//! ([`Store::open_split`]) files the log under the state class,
//! per the XDG base-directory split. Profile ids are
//! charset-validated ([`ProfileId`]), so a path built from one
//! cannot leave `profiles/`. Writes are atomic (temp file +
//! fsync + rename); disclosure lines are appended and synced one
//! record at a time. The log records profile lifecycle and
//! pre-delivery disclosures.
//!
//! Opening a split store migrates a pre-split disclosure log out
//! of the data root (see [`migrate_disclosure_log`]): the move is
//! hash-verified and recorded in `<state>/migrations.jsonl`, and
//! an interrupted migration reconciles at the next open instead
//! of corrupting either copy.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::canon::Canon;
use crate::consent::{ConsentProfile, PlaylistDefinition, PlaylistId, ProfileId};
use crate::error::{MesmerError, MesmerResult};

/// The env var naming the data directory.
pub const DATA_DIR_ENV: &str = "MESMER_DATA_DIR";
/// The env var naming the state directory (the disclosure log's
/// home in the split layout).
pub const STATE_DIR_ENV: &str = "MESMER_STATE_DIR";
/// Largest profile file the store will read.
const PROFILE_FILE_BYTES_MAX: u64 = 64 * 1024;
/// Largest playlist file the store will read.
const PLAYLIST_FILE_BYTES_MAX: u64 = 64 * 1024;
const DISCLOSURE_FILE: &str = "disclosure.jsonl";
const MIGRATIONS_FILE: &str = "migrations.jsonl";
/// Chunk size for streaming hashes and copies during the
/// disclosure-log migration: memory stays bounded by this,
/// never by the log's size.
const MIGRATION_CHUNK_BYTES: usize = 64 * 1024;
const PROFILES_DIR: &str = "profiles";
const PLAYLISTS_DIR: &str = "playlists";

fn io_error(context: &str, e: &std::io::Error) -> MesmerError {
    MesmerError::new("MESMER-STORE-IO", format!("{context}: {e}"))
}

/// Write `bytes` to `path` atomically (temp file + fsync +
/// rename). The temp name is unique per write (pid + sequence):
/// two concurrent writes of one record must never share a temp
/// file and interleave into a torn rename. A failed write leaves
/// no temp debris behind.
fn write_atomic(path: &Path, bytes: &[u8]) -> MesmerResult<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::SeqCst);
    let tmp = path.with_extension(format!("json.tmp-{}-{seq}", std::process::id()));
    let written = (|| -> MesmerResult<()> {
        let mut file = File::create(&tmp).map_err(|e| io_error("cannot create temp", &e))?;
        file.write_all(bytes)
            .map_err(|e| io_error("cannot write temp", &e))?;
        file.sync_all()
            .map_err(|e| io_error("cannot sync temp", &e))?;
        drop(file);
        fs::rename(&tmp, path).map_err(|e| io_error("cannot commit record", &e))
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

fn unix_now_s() -> MesmerResult<i64> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| MesmerError::new("MESMER-STORE-IO", format!("clock before epoch: {e}")))?;
    i64::try_from(secs.as_secs())
        .map_err(|_| MesmerError::new("MESMER-STORE-IO", "unix time overflows i64"))
}

/// Lowercase hex encoding (migration records name hashes).
fn hex_lower(bytes: &[u8]) -> String {
    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        out.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Stream-hash one file: (byte count, SHA-256 hex). Memory is
/// bounded by [`MIGRATION_CHUNK_BYTES`], never by the file size.
fn hash_file(path: &Path) -> MesmerResult<(u64, String)> {
    let mut file = File::open(path).map_err(|e| io_error("cannot open for hashing", &e))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; MIGRATION_CHUNK_BYTES];
    let mut total_bytes: u64 = 0;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| io_error("cannot read for hashing", &e))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total_bytes = total_bytes
            .checked_add(read as u64)
            .ok_or_else(|| MesmerError::new("MESMER-STORE-IO", "file size overflows u64"))?;
    }
    Ok((total_bytes, hex_lower(&hasher.finalize())))
}

/// One migration act, as recorded in `<state>/migrations.jsonl`.
#[derive(Serialize)]
struct MigrationRecord<'a> {
    at_unix_s: i64,
    kind: &'a str,
    from: String,
    to: String,
    bytes: u64,
    sha256_before: &'a str,
    sha256_after: String,
}

/// Append the record of one migration act and sync it. A
/// migration that cannot be recorded refuses the open, the same
/// fail-closed shape as a disclosure that cannot be recorded
/// refusing a delivery.
fn record_migration(state_root: &Path, record: &MigrationRecord<'_>) -> MesmerResult<()> {
    let mut line = serde_json::to_string(record)
        .map_err(|e| MesmerError::new("MESMER-STORE-IO", e.to_string()))?;
    line.push('\n');
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(state_root.join(MIGRATIONS_FILE))
        .map_err(|e| io_error("cannot open migrations log", &e))?;
    file.write_all(line.as_bytes())
        .map_err(|e| io_error("cannot record migration", &e))?;
    file.sync_data()
        .map_err(|e| io_error("cannot sync migrations log", &e))
}

/// Move `from` to `to` (which does not exist), preserving bytes:
/// rename, or — across filesystems — copy to a temp beside `to`,
/// verify the temp against `expected_hash`, rename it into
/// place, then remove the source. A failed copy leaves the
/// source untouched and no partial file at `to`.
fn move_verified(from: &Path, to: &Path, expected_hash: &str) -> MesmerResult<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let temp = to.with_extension("jsonl.mig-tmp");
    let copied = (|| -> MesmerResult<()> {
        let mut source = File::open(from).map_err(|e| io_error("cannot open log to move", &e))?;
        let mut dest = File::create(&temp).map_err(|e| io_error("cannot create moved log", &e))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; MIGRATION_CHUNK_BYTES];
        loop {
            let read = source
                .read(&mut buffer)
                .map_err(|e| io_error("cannot read log to move", &e))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            dest.write_all(&buffer[..read])
                .map_err(|e| io_error("cannot write moved log", &e))?;
        }
        if hex_lower(&hasher.finalize()) != expected_hash {
            return Err(MesmerError::new(
                "MESMER-STORE-IO",
                "moved log failed hash verification",
            ));
        }
        dest.sync_all()
            .map_err(|e| io_error("cannot sync moved log", &e))?;
        drop(dest);
        fs::rename(&temp, to).map_err(|e| io_error("cannot commit moved log", &e))
    })();
    if copied.is_err() {
        let _ = fs::remove_file(&temp);
        return copied;
    }
    fs::remove_file(from).map_err(|e| io_error("cannot remove log after move", &e))
}

/// Append `source` onto `dest`, verifying the appended bytes
/// against `source_hash` and the resulting size against
/// `dest_bytes_before + source_bytes`.
fn append_file_verified(
    source: &Path,
    dest: &Path,
    source_bytes: u64,
    source_hash: &str,
    dest_bytes_before: u64,
) -> MesmerResult<()> {
    let mut from = File::open(source).map_err(|e| io_error("cannot open log to merge", &e))?;
    let mut to = OpenOptions::new()
        .append(true)
        .open(dest)
        .map_err(|e| io_error("cannot open log to merge into", &e))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; MIGRATION_CHUNK_BYTES];
    loop {
        let read = from
            .read(&mut buffer)
            .map_err(|e| io_error("cannot read log to merge", &e))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        to.write_all(&buffer[..read])
            .map_err(|e| io_error("cannot append merged log", &e))?;
    }
    if hex_lower(&hasher.finalize()) != source_hash {
        return Err(MesmerError::new(
            "MESMER-STORE-IO",
            "merged log tail failed hash verification",
        ));
    }
    to.sync_data()
        .map_err(|e| io_error("cannot sync merged log", &e))?;
    drop(to);
    let merged_bytes = fs::metadata(dest)
        .map_err(|e| io_error("cannot stat merged log", &e))?
        .len();
    let expected_bytes = dest_bytes_before
        .checked_add(source_bytes)
        .ok_or_else(|| MesmerError::new("MESMER-STORE-IO", "merged log size overflows u64"))?;
    if merged_bytes != expected_bytes {
        return Err(MesmerError::new(
            "MESMER-STORE-IO",
            "merged log size mismatch",
        ));
    }
    Ok(())
}

/// Reconcile the disclosure log into the state root, once, at
/// open. States (data-root log × state-root log):
///
/// - state present, data absent: the split layout already;
///   nothing to do.
/// - data present, state absent: the pre-split layout — move
///   the log and verify the moved bytes against the pre-move
///   hash.
/// - both present, identical bytes: an interrupted copy left
///   the duplicate — the state copy stands, the data copy is
///   removed.
/// - both present, differing: a pre-split binary appended after
///   a migration — the data log's lines are appended to the
///   state log (both are append-only records; nothing is
///   dropped) and the data copy is removed.
///
/// Concurrent openers racing the move reconcile by re-check:
/// the loser of the rename finds the state log already holding
/// exactly the bytes it hashed and stands down unrecorded (the
/// winner writes the record). Every completed act is recorded
/// in `<state>/migrations.jsonl` with the hashes that verified
/// it. Any failure refuses the open.
fn migrate_disclosure_log(data_root: &Path, state_root: &Path) -> MesmerResult<()> {
    if data_root == state_root {
        return Ok(());
    }
    let data_log = data_root.join(DISCLOSURE_FILE);
    let state_log = state_root.join(DISCLOSURE_FILE);
    if !data_log.exists() {
        return Ok(());
    }
    let (data_bytes, data_hash) = hash_file(&data_log)?;
    let at_unix_s = unix_now_s()?;
    let record = |kind: &'static str, sha256_after: String| {
        record_migration(
            state_root,
            &MigrationRecord {
                at_unix_s,
                kind,
                from: data_log.display().to_string(),
                to: state_log.display().to_string(),
                bytes: data_bytes,
                sha256_before: &data_hash,
                sha256_after,
            },
        )
    };
    if !state_log.exists() {
        if let Err(e) = move_verified(&data_log, &state_log, &data_hash) {
            // A concurrent opener may have completed the same
            // move; stand down if the state log now holds
            // exactly the bytes hashed above.
            let raced = !data_log.exists()
                && state_log.exists()
                && matches!(hash_file(&state_log), Ok((_, h)) if h == data_hash);
            if !raced {
                return Err(e);
            }
            return Ok(());
        }
        let (_, moved_hash) = hash_file(&state_log)?;
        if moved_hash != data_hash {
            return Err(MesmerError::new(
                "MESMER-STORE-IO",
                "disclosure log changed during migration move",
            ));
        }
        return record("disclosure_log_moved", moved_hash);
    }
    let (state_bytes, state_hash) = hash_file(&state_log)?;
    if state_hash == data_hash {
        fs::remove_file(&data_log).map_err(|e| io_error("cannot remove migrated log copy", &e))?;
        return record("disclosure_log_deduped", state_hash);
    }
    append_file_verified(&data_log, &state_log, data_bytes, &data_hash, state_bytes)?;
    let (_, merged_hash) = hash_file(&state_log)?;
    fs::remove_file(&data_log).map_err(|e| io_error("cannot remove merged log copy", &e))?;
    record("disclosure_log_merged", merged_hash)
}

/// Events recorded by the append-only disclosure log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DisclosureEvent {
    ProfileCreated,
    ProfileAmended,
    ProfileRevoked,
    DeliveryDisclosed,
    EngagementRecorded,
    ReplayTriggerIssued,
    SessionOpened,
    SessionClosed,
    PlaylistCreated,
    PlaylistDeleted,
    PlaylistRunStarted,
    PlaylistEntryOpened,
    PlaylistRunHalted,
    PlaylistRunCompleted,
}

/// One disclosure line.
#[derive(Clone, Debug, Serialize)]
pub struct DisclosureRecord<'a> {
    pub at_unix_s: i64,
    pub event: DisclosureEvent,
    pub profile_id: &'a str,
    pub detail: Value,
}

/// The on-disk store. Owns nothing but its root paths: the
/// data root (profiles, playlists) and the state root (the
/// disclosure log). The two coincide in the legacy layout.
#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
    state_root: PathBuf,
    profile_file_bytes_max: u64,
    playlist_file_bytes_max: u64,
}

impl Store {
    /// Open (creating if absent) a store rooted at `root`, in
    /// the legacy single-directory layout: profiles and the
    /// disclosure log share the root.
    pub fn open(root: impl Into<PathBuf>) -> MesmerResult<Store> {
        let root = root.into();
        Store::open_split(root.clone(), root)
    }

    /// Open (creating if absent) a split store: profiles and
    /// playlists under `data_root`, the disclosure log under
    /// `state_root`. A pre-split disclosure log found in
    /// `data_root` migrates to `state_root` before the store
    /// serves (see [`migrate_disclosure_log`]); a migration
    /// that cannot be verified refuses the open — a store that
    /// cannot account for its disclosure log does not serve.
    pub fn open_split(
        data_root: impl Into<PathBuf>,
        state_root: impl Into<PathBuf>,
    ) -> MesmerResult<Store> {
        let root = data_root.into();
        let state_root = state_root.into();
        fs::create_dir_all(root.join(PROFILES_DIR))
            .map_err(|e| io_error("cannot create data dir", &e))?;
        fs::create_dir_all(&state_root).map_err(|e| io_error("cannot create state dir", &e))?;
        migrate_disclosure_log(&root, &state_root)?;
        Ok(Store {
            root,
            state_root,
            profile_file_bytes_max: PROFILE_FILE_BYTES_MAX,
            playlist_file_bytes_max: PLAYLIST_FILE_BYTES_MAX,
        })
    }

    /// Override the per-file read limits (the config file's
    /// `profile_file_bytes_max` / `playlist_file_bytes_max`).
    /// The compiled-in maxima remain the defaults.
    pub fn with_limits(mut self, profile_file_bytes_max: u64, playlist_file_bytes_max: u64) -> Store {
        self.profile_file_bytes_max = profile_file_bytes_max;
        self.playlist_file_bytes_max = playlist_file_bytes_max;
        self
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The state root: the disclosure log's directory.
    pub fn state_root(&self) -> &Path {
        &self.state_root
    }

    pub fn disclosure_path(&self) -> PathBuf {
        self.state_root.join(DISCLOSURE_FILE)
    }

    fn profile_path(&self, id: &ProfileId) -> PathBuf {
        self.root
            .join(PROFILES_DIR)
            .join(format!("{}.json", id.as_str()))
    }

    /// Load a profile. `Ok(None)` when absent; a present but
    /// invalid file is `MESMER-STORE-CORRUPT`, never served.
    pub fn get(&self, id: &ProfileId) -> MesmerResult<Option<ConsentProfile>> {
        let path = self.profile_path(id);
        let file = match File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io_error("cannot open profile", &e)),
        };
        let mut bytes = Vec::new();
        file.take(self.profile_file_bytes_max + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| io_error("cannot read profile", &e))?;
        if bytes.len() as u64 > self.profile_file_bytes_max {
            return Err(MesmerError::new(
                "MESMER-STORE-CORRUPT",
                "profile file too large",
            ));
        }
        let profile: ConsentProfile = serde_json::from_slice(&bytes)
            .map_err(|e| MesmerError::new("MESMER-STORE-CORRUPT", e.to_string()))?;
        profile
            .validate()
            .map_err(|e| MesmerError::new("MESMER-STORE-CORRUPT", e.message))?;
        if &profile.profile_id != id {
            return Err(MesmerError::new(
                "MESMER-STORE-CORRUPT",
                "profile id mismatch",
            ));
        }
        Ok(Some(profile))
    }

    /// Write a profile atomically (temp + fsync + rename).
    pub fn put(&self, profile: &ConsentProfile) -> MesmerResult<()> {
        let bytes = serde_json::to_vec_pretty(profile)
            .map_err(|e| MesmerError::new("MESMER-STORE-IO", e.to_string()))?;
        write_atomic(&self.profile_path(&profile.profile_id), &bytes)
    }

    /// Delete a profile. Returns whether one existed.
    pub fn delete(&self, id: &ProfileId) -> MesmerResult<bool> {
        match fs::remove_file(self.profile_path(id)) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(io_error("cannot delete profile", &e)),
        }
    }

    // ── Playlists (1.1.0, playlists SPEC §4.5) ───────────────────

    fn playlist_path(&self, profile: &ProfileId, id: &PlaylistId) -> PathBuf {
        self.root
            .join(PLAYLISTS_DIR)
            .join(profile.as_str())
            .join(format!("{}.json", id.as_str()))
    }

    fn profile_playlists_dir(&self, profile: &ProfileId) -> PathBuf {
        self.root.join(PLAYLISTS_DIR).join(profile.as_str())
    }

    /// Write a playlist atomically, like a profile.
    pub fn put_playlist(&self, playlist: &PlaylistDefinition) -> MesmerResult<()> {
        let dir = self.profile_playlists_dir(&playlist.profile_id);
        fs::create_dir_all(&dir).map_err(|e| io_error("cannot create playlists dir", &e))?;
        let bytes = serde_json::to_vec_pretty(playlist)
            .map_err(|e| MesmerError::new("MESMER-STORE-IO", e.to_string()))?;
        write_atomic(
            &self.playlist_path(&playlist.profile_id, &playlist.playlist_id),
            &bytes,
        )
    }

    /// Load a playlist. `Ok(None)` when absent; a present but
    /// invalid file is `MESMER-STORE-CORRUPT`, never served.
    /// Validation is the full structural validation against
    /// canon (SPEC §2.1): a stored definition that no longer
    /// validates does not exist as a playlist.
    pub fn get_playlist(
        &self,
        profile: &ProfileId,
        id: &PlaylistId,
        canon: &Canon,
    ) -> MesmerResult<Option<PlaylistDefinition>> {
        let path = self.playlist_path(profile, id);
        let file = match File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io_error("cannot open playlist", &e)),
        };
        let mut bytes = Vec::new();
        file.take(self.playlist_file_bytes_max + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| io_error("cannot read playlist", &e))?;
        if bytes.len() as u64 > self.playlist_file_bytes_max {
            return Err(MesmerError::new(
                "MESMER-STORE-CORRUPT",
                "playlist file too large",
            ));
        }
        let playlist: PlaylistDefinition = serde_json::from_slice(&bytes)
            .map_err(|e| MesmerError::new("MESMER-STORE-CORRUPT", e.to_string()))?;
        playlist
            .validate(canon)
            .map_err(|e| MesmerError::new("MESMER-STORE-CORRUPT", e.message))?;
        if &playlist.profile_id != profile || &playlist.playlist_id != id {
            return Err(MesmerError::new(
                "MESMER-STORE-CORRUPT",
                "playlist id mismatch",
            ));
        }
        Ok(Some(playlist))
    }

    /// Delete one playlist. Returns whether one existed.
    pub fn delete_playlist(&self, profile: &ProfileId, id: &PlaylistId) -> MesmerResult<bool> {
        match fs::remove_file(self.playlist_path(profile, id)) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(io_error("cannot delete playlist", &e)),
        }
    }

    /// The playlist ids stored for one profile (file stems that
    /// parse as ids; anything else in the directory is debris,
    /// not data).
    pub fn list_playlist_ids(&self, profile: &ProfileId) -> MesmerResult<Vec<PlaylistId>> {
        let dir = self.profile_playlists_dir(profile);
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(io_error("cannot list playlists", &e)),
        };
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| io_error("cannot list playlists", &e))?;
            let name = entry.file_name();
            if let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".json"))
                && let Ok(id) = PlaylistId::try_from(stem.to_string())
            {
                ids.push(id);
            }
        }
        ids.sort();
        Ok(ids)
    }

    /// Delete a profile's whole playlist directory (revocation,
    /// SPEC §4.5). Returns the ids that were removed.
    pub fn delete_profile_playlists(&self, profile: &ProfileId) -> MesmerResult<Vec<PlaylistId>> {
        let ids = self.list_playlist_ids(profile)?;
        if !ids.is_empty() {
            fs::remove_dir_all(self.profile_playlists_dir(profile))
                .map_err(|e| io_error("cannot delete playlists dir", &e))?;
        }
        Ok(ids)
    }

    /// Count one profile's disclosed deliveries in
    /// `[day_start_unix_s, day_end_unix_s)`, read from the
    /// disclosure log (the programme day-cadence input, SPEC
    /// §4.3). Lines that do not parse are not deliveries and are
    /// not counted.
    pub fn deliveries_between(
        &self,
        profile_id: &str,
        day_start_unix_s: i64,
        day_end_unix_s: i64,
    ) -> MesmerResult<u32> {
        let text = match fs::read_to_string(self.disclosure_path()) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(io_error("cannot read disclosure log", &e)),
        };
        let mut count: u32 = 0;
        for line in text.lines() {
            let Ok(record) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let at = record["at_unix_s"].as_i64().unwrap_or(i64::MIN);
            if record["event"] == "delivery_disclosed"
                && record["profile_id"] == profile_id
                && (day_start_unix_s..day_end_unix_s).contains(&at)
            {
                count = count.saturating_add(1);
            }
        }
        Ok(count)
    }

    /// Append one record to the disclosure seam and sync it.
    pub fn append_disclosure(&self, record: &DisclosureRecord<'_>) -> MesmerResult<()> {
        let mut line = serde_json::to_string(record)
            .map_err(|e| MesmerError::new("MESMER-STORE-IO", e.to_string()))?;
        assert!(!line.contains('\n'), "compact JSON is one line");
        line.push('\n');
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.disclosure_path())
            .map_err(|e| io_error("cannot open disclosure log", &e))?;
        file.write_all(line.as_bytes())
            .map_err(|e| io_error("cannot append disclosure", &e))?;
        file.sync_data()
            .map_err(|e| io_error("cannot sync disclosure", &e))
    }
}
