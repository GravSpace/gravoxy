//! Atomic snapshot publication and the in-memory pointer the data plane reads.
//!
//! This is the commit point described in SYSTEM_ARCHITECTURE step 3:
//!
//! 1. Write the candidate to `active.json.tmp` with a restrictive mode.
//! 2. `fsync` the file, then `fsync` the directory so the rename is durable.
//! 3. `rename` over `active.json` — atomic on POSIX filesystems.
//! 4. Swap the in-memory `Arc`; this step performs no I/O and cannot fail
//!    normally, which is what makes the previous step the real commit.
//!
//! A restart before step 3 keeps the previous snapshot. A restart after step 3
//! uses the committed one, even if the HTTP response never reached the browser.
//!
//! # Why the in-memory swap is separate
//!
//! If the process died between the rename and the swap, the file is ahead of
//! memory. Startup reconciles by loading the file, so the file is the source of
//! truth and memory is always rebuilt from it.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use arc_swap::ArcSwapOption;
use gravoxy_core::Snapshot;
use tokio::sync::Mutex;

use crate::proxy::compiled_custom::{compile_snapshot_routes, CompiledRouteMeta};

/// Active routing snapshot paired with pre-compiled hot-path metadata.
pub struct LoadedSnapshot {
    pub snapshot: Arc<Snapshot>,
    pub routes: HashMap<String, CompiledRouteMeta>,
}

impl LoadedSnapshot {
    fn from_snapshot(snapshot: Snapshot) -> Self {
        let routes = compile_snapshot_routes(&snapshot);
        Self {
            snapshot: Arc::new(snapshot),
            routes,
        }
    }
}

/// Guard the snapshot directory while a publication is in flight, so two
/// activations cannot interleave their temporary files.
pub struct SnapshotStore {
    dir: PathBuf,
    active_path: PathBuf,
    current: ArcSwapOption<LoadedSnapshot>,
    publish_lock: Mutex<()>,
}

impl SnapshotStore {
    /// Create a store rooted at `dir`, loading any snapshot already on disk.
    ///
    /// A snapshot that fails verification is *not* loaded: the caller decides
    /// whether that is a startup failure (readiness false) or a degraded state.
    /// The reason is returned so readiness can report it without the file body.
    pub fn open(dir: &Path) -> Result<(Self, Option<String>)> {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("create snapshot directory {}", dir.display()))?;
        let active_path = dir.join("active.json");

        let (initial, warning) = match load_verified(&active_path) {
            Ok(Some(snapshot)) => (Some(snapshot), None),
            Ok(None) => (None, None),
            Err(reason) => (None, Some(reason)),
        };

        Ok((
            Self {
                dir: dir.to_path_buf(),
                active_path,
                current: ArcSwapOption::new(initial.map(|s| Arc::new(LoadedSnapshot::from_snapshot(s)))),
                publish_lock: Mutex::new(()),
            },
            warning,
        ))
    }

    /// Snapshot currently serving requests, if any.
    pub fn current(&self) -> Option<Arc<Snapshot>> {
        self.current.load_full().map(|loaded| Arc::clone(&loaded.snapshot))
    }

    /// Snapshot and pre-compiled route metadata in a single atomic load.
    pub fn current_loaded(&self) -> Option<Arc<LoadedSnapshot>> {
        self.current.load_full()
    }

    /// Whether a valid snapshot is loaded. False means no route may be served.
    pub fn is_ready(&self) -> bool {
        self.current.load().is_some()
    }

    /// Publish a candidate: write, sync, rename, then swap.
    ///
    /// The returned snapshot is the one now serving. On error the previous
    /// snapshot keeps serving and no file was replaced.
    ///
    /// # Errors
    /// Fails when the temporary file cannot be written or synced, or when the
    /// rename fails. In every failure case the active file is untouched.
    pub async fn publish(&self, candidate: &Snapshot) -> Result<Snapshot> {
        candidate
            .verify()
            .map_err(|err| anyhow::anyhow!("candidate snapshot is invalid: {err}"))?;

        let _guard = self.publish_lock.lock().await;

        // Serialise before touching the filesystem: a serialisation failure must
        // not leave a partial file behind.
        let bytes = serde_json::to_vec_pretty(candidate).context("serialise snapshot")?;

        let dir = self.dir.clone();
        let active = self.active_path.clone();
        let snapshot = candidate.clone();

        // File I/O is blocking; keep it off the reactor.
        tokio::task::spawn_blocking(move || -> Result<()> {
            let tmp = dir.join(format!(
                "active.{}.tmp",
                std::process::id()
            ));

            {
                let mut file = open_private(&tmp)?;
                file.write_all(&bytes).context("write snapshot")?;
                file.flush().context("flush snapshot")?;
                // Data must be on disk before the rename is durable.
                file.sync_all().context("fsync snapshot")?;
            }

            std::fs::rename(&tmp, &active).context("promote snapshot")?;

            // The rename itself must be durable, which needs the directory synced.
            sync_dir(&dir)?;
            Ok(())
        })
        .await
        .context("snapshot task")??;

        // No I/O past this point: the pointer swap is the acknowledgement point.
        self.current.store(Some(Arc::new(LoadedSnapshot::from_snapshot(snapshot.clone()))));
        Ok(snapshot)
    }

    /// Path of the active snapshot file. Used by operator-facing diagnostics.
    #[allow(dead_code)]
    pub fn active_path(&self) -> &Path {
        &self.active_path
    }

    /// Publish synchronously. Only for tests and startup paths that are not already
    /// inside a runtime; production activations go through `publish`.
    #[cfg(test)]
    pub fn publish_blocking(&self, candidate: &Snapshot) -> anyhow::Result<Snapshot> {
        use std::io::Write;

        candidate
            .verify()
            .map_err(|err| anyhow::anyhow!("candidate snapshot is invalid: {err}"))?;
        let bytes = serde_json::to_vec_pretty(candidate).context("serialise snapshot")?;
        let tmp = self.dir.join(format!("active.{}.tmp", std::process::id()));
        {
            let mut file = open_private(&tmp)?;
            file.write_all(&bytes).context("write snapshot")?;
            file.flush().context("flush snapshot")?;
            file.sync_all().context("fsync snapshot")?;
        }
        std::fs::rename(&tmp, &self.active_path).context("promote snapshot")?;
        sync_dir(&self.dir)?;
        self.current
            .store(Some(Arc::new(LoadedSnapshot::from_snapshot(candidate.clone()))));
        Ok(candidate.clone())
    }
}

/// Open a file for writing with mode 0600 on Unix.
fn open_private(path: &Path) -> Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .with_context(|| format!("open {} for writing", path.display()))
}

/// fsync a directory so a rename inside it is durable.
fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        let handle = std::fs::File::open(dir)
            .with_context(|| format!("open directory {} for sync", dir.display()))?;
        handle
            .sync_all()
            .with_context(|| format!("fsync directory {}", dir.display()))?;
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
    Ok(())
}

/// Load and verify a snapshot file.
///
/// Returns `Ok(None)` when the file does not exist. Returns `Err` with a reason
/// when the file exists but is unreadable or fails verification, so the caller
/// can report readiness failure without serving corrupt data (SEC-06).
fn load_verified(path: &Path) -> std::result::Result<Option<Snapshot>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("snapshot file cannot be read: {err}")),
    };
    let mut snapshot: Snapshot = serde_json::from_slice(&bytes)
        .map_err(|_| "snapshot file is not valid JSON for this version".to_string())?;
    snapshot
        .verify_json_bytes(&bytes)
        .map_err(|_| "snapshot failed its integrity check".to_string())?;
    snapshot.hydrate_custom_configs();
    Ok(Some(snapshot))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use gravoxy_core::revision::{ProxyHost, RevisionPayload};
    use gravoxy_core::{Hostname, RevisionId, Upstream};
    use time::OffsetDateTime;

    fn payload(name: &str) -> RevisionPayload {
        RevisionPayload::new(vec![ProxyHost::proxy(
            Hostname::parse(name).unwrap(),
            Upstream::parse("http://203.0.113.10:8080").unwrap(),
        )])
    }

    fn snapshot(name: &str, revision: &str) -> Snapshot {
        Snapshot::build(
            &RevisionId::new(revision).unwrap(),
            &payload(name),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[tokio::test]
    async fn open_should_start_empty_without_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let (store, warning) = SnapshotStore::open(dir.path()).unwrap();
        assert!(!store.is_ready());
        assert!(warning.is_none());
    }

    #[tokio::test]
    async fn publish_should_make_snapshot_ready() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        let candidate = snapshot("app.example.com", "rev_aaaa");
        store.publish(&candidate).await.unwrap();
        assert!(store.is_ready());
        assert!(store.current().is_some());
    }

    #[tokio::test]
    async fn publish_should_replace_previous_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        store
            .publish(&snapshot("one.example.com", "rev_aaaa"))
            .await
            .unwrap();
        store
            .publish(&snapshot("two.example.com", "rev_bbbb"))
            .await
            .unwrap();

        let current = store.current().unwrap();
        assert!(current.lookup("two.example.com").is_some());
        assert!(current.lookup("one.example.com").is_none());
    }

    #[tokio::test]
    async fn restart_should_reload_the_committed_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        {
            let (store, _) = SnapshotStore::open(dir.path()).unwrap();
            store
                .publish(&snapshot("persist.example.com", "rev_aaaa"))
                .await
                .unwrap();
        }
        // A new process opening the same directory must serve the same revision.
        let (store, warning) = SnapshotStore::open(dir.path()).unwrap();
        assert!(warning.is_none());
        let current = store.current().expect("snapshot should be loaded");
        assert_eq!(current.revision.as_str(), "rev_aaaa");
        assert!(current.lookup("persist.example.com").is_some());
    }

    #[tokio::test]
    async fn corrupt_snapshot_should_be_refused_at_startup() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("active.json"), b"{ not json").unwrap();
        let (store, warning) = SnapshotStore::open(dir.path()).unwrap();
        assert!(!store.is_ready(), "corrupt snapshot must not serve");
        assert!(warning.is_some());
    }

    #[tokio::test]
    async fn tampered_snapshot_should_be_refused_at_startup() {
        let dir = tempfile::tempdir().unwrap();
        {
            let (store, _) = SnapshotStore::open(dir.path()).unwrap();
            store
                .publish(&snapshot("app.example.com", "rev_aaaa"))
                .await
                .unwrap();
        }
        // Rewrite the file with a payload the checksum no longer matches.
        let path = dir.path().join("active.json");
        let raw = std::fs::read_to_string(&path).unwrap();
        let tampered = raw.replace("203.0.113.10", "198.51.100.10");
        std::fs::write(&path, tampered).unwrap();

        let (store, warning) = SnapshotStore::open(dir.path()).unwrap();
        assert!(!store.is_ready());
        assert!(warning.is_some());
    }

    #[tokio::test]
    async fn publish_should_reject_unverified_candidate() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        let mut bad = snapshot("app.example.com", "rev_aaaa");
        bad.checksum = "deadbeef".to_string();
        assert!(store.publish(&bad).await.is_err());
        assert!(!store.is_ready(), "a rejected candidate must not become active");
    }

    #[tokio::test]
    async fn failed_publish_should_keep_previous_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        store
            .publish(&snapshot("good.example.com", "rev_aaaa"))
            .await
            .unwrap();

        let mut bad = snapshot("bad.example.com", "rev_bbbb");
        bad.checksum = "deadbeef".to_string();
        let _ = store.publish(&bad).await;

        let current = store.current().unwrap();
        assert_eq!(current.revision.as_str(), "rev_aaaa");
        assert!(current.lookup("good.example.com").is_some());
    }

    #[tokio::test]
    async fn no_temporary_file_should_remain_after_publish() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        store
            .publish(&snapshot("app.example.com", "rev_aaaa"))
            .await
            .unwrap();
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .ends_with(".tmp")
            })
            .collect();
        assert!(leftovers.is_empty(), "temporary file was left behind");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn snapshot_file_should_be_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        store
            .publish(&snapshot("app.example.com", "rev_aaaa"))
            .await
            .unwrap();
        let mode = std::fs::metadata(dir.path().join("active.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "snapshot must not be world readable");
    }
}
