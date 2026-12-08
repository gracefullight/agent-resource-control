//! Atomic, forward-only SQLite migrations with compiled inputs.
//!
//! Callers own the single writer; no pool, background worker, or cleanup starts
//! here. Store resource metadata, never credentials or original chat text.

pub mod adapter_installation;
/// Phase 4 Lane B (task-2b).
pub mod adaptive_windows;
pub mod artifact_records;
pub mod attribution;
pub mod audit;
pub mod births;
pub mod cleanup_summary;
pub mod container_artifacts;
pub mod conversation_records;
pub mod footprint;
pub mod gc_ledger;
pub mod governor;
mod history;
pub mod hook_event;
pub mod job_meter;
pub mod jobs;
pub mod learning;
/// Phase 4 Lane A (task-2a).
pub mod learning_stats;
pub mod leases;
pub mod meter_core_hours;
mod migration;
pub mod plugin_switch;
pub mod policy;
pub mod pressure_alerts;
pub mod project_roots;
pub mod reaper;
pub mod request;
/// Phase 4 closeout: responsiveness probe samples (Lane A).
pub mod responsiveness;
pub mod rollup;
/// Phase 4 Lane C (task-2c).
pub mod rollup_trend;
pub mod savings;
pub mod sweep_switch;
pub mod telemetry_queue;
pub mod traffic_waiting;
pub mod usage_summary;

pub use migration::{
    assess_schema, Migration, MigrationError, SchemaCompatibility, SchemaStatus, MIGRATIONS,
    MIGRATION_ID,
};
use rusqlite::Connection;
use std::{error::Error, fs, io, path::Path, time::Duration};

pub type StorageResult<T> = Result<T, Box<dyn Error>>;

/// Resolve the user-local path through arc-core, then open and migrate it.
pub fn open_default() -> StorageResult<Connection> {
    open_and_migrate(arc_core::database_path()?)
}

/// Configure a local connection and atomically apply its pending migrations.
pub fn open_and_migrate(path: impl AsRef<Path>) -> StorageResult<Connection> {
    #[cfg(test)]
    let _one_at_a_time = test_open::serial();
    migration::validate_registry(MIGRATIONS)?;
    let mut connection = open_connection(path.as_ref())?;
    migration::migrate(&mut connection, MIGRATIONS)?;
    Ok(connection)
}

fn open_connection(path: &Path) -> StorageResult<Connection> {
    if path.as_os_str().is_empty() || path == Path::new(":memory:") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a local database file is required",
        )
        .into());
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let connection = Connection::open(path)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.execute_batch("PRAGMA foreign_keys=ON;")?;
    let mode: String = connection.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(io::Error::other("database did not enable WAL").into());
    }
    Ok(connection)
}

/// Unit tests only: create and migrate one fresh database at a time. Hundreds
/// of libtest threads creating SQLite files at once spend their time in the
/// kernel instead (on macOS, 8 threads took 25 s wall and 120 s system time
/// for this crate's unit tests against 12 s and 13 s when serialised here).
/// Every test still opens its own file through this production path; only
/// the overlap of the open-and-migrate step is removed. Production and every
/// other crate never compile this.
#[cfg(test)]
pub(crate) mod test_open {
    use rusqlite::Connection;
    use std::{
        fs, io,
        path::Path,
        sync::{Mutex, MutexGuard, OnceLock},
    };

    static OPEN: Mutex<()> = Mutex::new(());

    pub(crate) fn serial() -> MutexGuard<'static, ()> {
        OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Open `path` through [`crate::open_and_migrate`]. A file that does not
    /// exist yet starts as a byte copy of one database this process created
    /// through that same production path, so the many fixtures that only
    /// need a current schema stop re-running every migration (about 30 ms of
    /// DDL each, serialised above); the open still assesses and verifies the
    /// copied history before returning. An existing file (an upgrade or
    /// reopen fixture) is opened as it is, and the migration tests keep
    /// migrating their own fresh files.
    pub(crate) fn migrated(path: &Path) -> crate::StorageResult<Connection> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(mut file) => io::Write::write_all(&mut file, template())?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
        crate::open_and_migrate(path)
    }

    /// The bytes of a database migrated once by [`crate::open_and_migrate`],
    /// checkpointed and closed so the main file holds every page.
    fn template() -> &'static [u8] {
        static TEMPLATE: OnceLock<Vec<u8>> = OnceLock::new();
        TEMPLATE.get_or_init(|| {
            let dir = std::env::temp_dir().join(format!(
                "arc-storage-template-{}-{}",
                std::process::id(),
                arc_core::process_identity::random_job_id().unwrap()
            ));
            let path = dir.join("template.sqlite3");
            let connection = crate::open_and_migrate(&path).unwrap();
            let busy: i64 = connection
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))
                .unwrap();
            assert_eq!(busy, 0, "template checkpoint was blocked");
            connection.close().map_err(|(_, error)| error).unwrap();
            assert!(!dir.join("template.sqlite3-wal").exists());
            let bytes = fs::read(&path).unwrap();
            fs::remove_dir_all(&dir).unwrap();
            bytes
        })
    }
}
