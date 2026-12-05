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
mod migration;
pub mod plugin_switch;
pub mod policy;
pub mod project_roots;
pub mod reaper;
pub mod request;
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
mod test_open {
    use std::sync::{Mutex, MutexGuard};

    static OPEN: Mutex<()> = Mutex::new(());

    pub(crate) fn serial() -> MutexGuard<'static, ()> {
        OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
